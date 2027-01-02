"""The hatchling. Same bones, same parts in the same order as the adult, so every vertex of one has its twin in the other.

Lengths are in the adult's scale: the finished hatchling is this shape times SIZE. Hips, chest, legs and wings keep the
adult's joints. The neck and the tail are shorter, and the head is large, round and big-eyed.
Loaded by forms.py."""
import numpy as np
import forms
from field import spline, unit

V = lambda *a: np.array(a, float)
SIZE = (5 / 1000) ** (1 / 3)                                     # 5 kg against the adult's 1000 kg
NECK_AT, TAIL_AT, NECK_K, TAIL_K = 6.6, 11.9, .50, .56           # trunk rows where neck and tail start, and their length
HEAD_K, TOE_K = 1.72, 1.12                                       # size of the head and of the toes against the adult's


# ---- anatomy -------------------------------------------------------------------------------------------
RADII = np.array([  # half width, up, down for each trunk row
    [.235, .180, .230], [.250, .190, .230], [.272, .215, .255], [.302, .255, .310], [.320, .305, .385], [.370, .335, .465], [.430, .365, .570],
    [.500, .390, .675], [.565, .395, .760], [.605, .395, .820], [.600, .390, .800], [.545, .390, .650], [.455, .385, .480],
    [.375, .350, .385], [.300, .295, .310], [.235, .240, .245], [.180, .186, .190], [.134, .140, .143], [.098, .103, .105], [.068, .072, .072], [.044, .047, .047]])
LIPS = [(.200, .200, -.006), (.200, .270, -.044), (.188, .340, -.062), (.168, .405, -.060), (.150, .460, -.056), (.134, .510, -.060), (.110, .556, -.064), (.072, .594, -.060), (.036, .614, -.056), (0, .619, -.056)]
JAWS = [(.192, .188, -.032), (.190, .262, -.070), (.177, .331, -.086), (.157, .394, -.084), (.139, .448, -.080), (.123, .496, -.083), (.099, .540, -.087), (.063, .574, -.083), (.031, .592, -.079), (0, .597, -.079)]


def anatomy(g):
    """Swaps the landmarks in shape.py."""
    T = g["TRUNK"].copy(); a, b = g["trunk"](NECK_AT)[0][1:], g["trunk"](TAIL_AT)[0][1:]; i = np.arange(len(T))[:, None]; c = T[:, :2]
    T[:, :2] = np.where(i < NECK_AT, a + NECK_K * (c - a), np.where(i > TAIL_AT, b + TAIL_K * (c - b), c)); T[:, 2:] = RADII
    T[:6, 1] -= (.05, .08, .09, .06, .03, .01); T[:6, 0] -= (.00, .02, .04, .05, .03, .01)                    # the nape runs straight into the back of the skull
    o = V(0, *(a + NECK_K * (g["trunk"](0)[0][1:] - a)))
    toes = g["toe_specs"]; arm, leg = g["ARM"], g["LEG"]
    def toe_specs():
        out = []
        for n, b, kk, m, t, r in toes():
            c = arm["paw"] if n[0] == "f" else leg["foot"]; w = r * 1.52; k = TOE_K
            q = [c + (p - c) * V(k, k, 1) for p in (b, kk, m, t)]
            if "dew" not in n: q[2][2], q[3][2] = w * .86 + .012, w * .66 + .012        # the soles stay on the ground
            out.append((n, *q, w))
        return out
    g.update(FORM="Baby", LID=(-4, .93, .78, .70), TRUNK=T, _TS=spline(T, g["_TN"]), HEAD_S=1.30 * HEAD_K, HEAD_ORG=o + V(0, .04, .02), JAW_HINGE=V(0, .060, -.040),
             EYE_C=V(.166, .310, .082), EYE_R=.0800, EYE_DIR=unit(V(.78, .62, .07)), toe_specs=toe_specs, lip_curve=lambda: spline(LIPS, 12), jaw_curve=lambda: spline(JAWS, 12), build=lambda S=None: build(g))


def build(g):
    """The sculpt: soft volumes, puppy fat, no muscle definition."""
    S = g["Sculpt"](); T = g["on_trunk"]; TR = g["TRUNK"]; ARM, LEG, WING = g["ARM"], g["LEG"], g["WING"]
    def line(rows, **kw): S.chain([(*T(i, a, f), r) for i, a, f, r in rows], **kw)
    S.g = 0
    S.sweep([[0, y, z, a, b, c] for y, z, a, b, c in TR], k=0, n=20)
    line([(.6, 90, .60, .03), (3, 90, .86, .05), (7, 90, .90, .07), (11, 90, .90, .07), (15, 90, .85, .04), (18.5, 90, .6, .01)], k=.09, both=False)
    S.ell((.24, -.92, 1.74), (.28, .40, .40), k=.30)                                                            # chest and shoulder in one soft mass
    S.ell((.26, 1.16, 1.86), (.27, .46, .40), k=.26)                                                            # rump
    S.g = 1
    a = ARM; sh, el, wr, pw = a["shoulder"], a["elbow"], a["wrist"], a["paw"]
    S.cone(sh, el, .245, .190, k=.08); S.muscle((.38, -.62, 2.12), sh + V(.02, .06, -.22), .22, flat=.80, up=(1, 0, 0), k=.14)
    S.muscle((.42, -.44, 1.92), el + V(-.01, .04, -.04), .215, flat=.90, up=(1, 0, 0), k=.12)
    S.cone(el, wr, .186, .142, k=.10); S.ell(wr, (.140, .138, .140), k=.06); S.cone(wr, pw + V(0, .02, .05), .142, .150, k=.06)
    S.ell(pw + V(0, .01, 0), (.188, .194, .128), k=.08); S.ell(pw + V(0, .090, -.065), (.125, .110, .075), k=.05)
    S.g = 2
    l = LEG; hp, kn, hk, ft = l["hip"], l["knee"], l["hock"], l["foot"]
    S.cone(hp, kn, .32, .225, k=.10); S.muscle((.26, 1.40, 2.00), kn + V(.0, .16, .02), .33, flat=.80, up=(1, 0, 0), k=.14)
    S.muscle((.32, 1.00, 1.94), kn + V(0, .04, .0), .27, flat=.86, up=(1, 0, 0), k=.14); S.ell(kn + V(0, .04, -.02), (.170, .180, .200), k=.14)
    S.cone(kn, hk, .205, .140, k=.12); S.muscle(kn + V(.01, .14, .02), hk + V(0, -.14, .08), .205, flat=.92, k=.12)
    S.ell(hk + V(0, .015, 0), (.134, .142, .144), k=.07); S.cone(hk, ft + V(0, .02, .06), .140, .152, k=.06)
    S.ell(ft + V(0, .01, .01), (.200, .210, .132), k=.08); S.ell(ft + V(0, .105, -.065), (.130, .115, .075), k=.05)
    for i, (name, b, kk, m, t, r) in enumerate(g["toe_specs"]()):
        S.g = 10 + i
        S.cone(b, kk, r * .92, r * .98, k=.03); S.cone(kk, m, r * .95, r * .88, k=.025); S.cone(m, t, r * .88, r * .70, k=.025)
        S.ell(t + V(0, 0, r * .10), (r * .72, r * .62, r * .64), k=.02)
        S.g = 1 if name[0] == "f" else 2; S.merge(10 + i, .032)
    S.g = 3
    rt, we, ww = WING["root"], WING["elbow"], WING["wrist"]
    S.cone(rt, we, .195, .118, k=.07); S.muscle((.24, -.92, 2.18), rt + (we - rt) * .42 + V(0, -.03, 0), .19, k=.11); S.muscle((.26, .10, 2.20), rt + (we - rt) * .48 + V(0, .02, 0), .18, k=.11)
    S.muscle((.28, -.17, 2.27), rt + (we - rt) * .44 + V(0, .02, -.01), .185, flat=1.1, k=.11)                     # no gap between these two
    S.ell(we + V(.01, .04, 0), (.112, .108, .106), k=.06); S.cone(we, ww, .114, .078, k=.06); S.ell(ww, (.116, .106, .090), fwd=ww - we, k=.05)
    S.cone(ww + V(-.02, .055, -.015), ww + V(.068, -.022, 0), .086, .084, k=.035)
    S.cone(ww + V(0, -.02, .02), ww + V(.10, -.17, .07), .060, .048, k=.05); S.cone(ww + V(.10, -.17, .07), ww + V(.13, -.26, .045), .050, .038, k=.02)
    head(S, g)
    S.g = 0
    S.merge(1, .17); S.merge(2, .17); S.merge(3, .17); S.merge(5, .20); S.merge(6, .07)
    return S.compile()


SKULL = [(0, .00, .070, .196, .196, .196),                          # the end cap is only smooth where up and down match
          (0, .11, .092, .246, .230, .152), (0, .22, .090, .252, .226, .140), (0, .315, .070, .228, .192, .124),
         (0, .390, .040, .188, .140, .106), (0, .450, .020, .158, .108, .094), (0, .505, .008, .136, .090, .086), (0, .555, -.004, .110, .074, .072), (0, .598, -.016, .070, .050, .048)]


def head(S, g):
    S.xf = g["head_matrix"](); open_ = lambda p: g["jaw_open"](p); H = V
    S.g = 5
    S.sweep(SKULL, k=0, n=24)
    S.chain([(.182, .262, .006, .044), (.172, .335, -.010, .044), (.152, .403, -.014, .042), (.135, .460, -.014, .040), (.117, .510, -.018, .040), (.090, .556, -.024, .038), (.043, .592, -.028, .034)], k=.045)
    S.ell(H(0, .556, .018), (.080, .058, .050), k=.05, both=False)                                          # round button nose
    S.chain([(.100, .372, .190, .020), (.140, .352, .196, .026), (.176, .310, .184, .030), (.200, .245, .160, .032), (.206, .170, .140, .036)], k=.050)      # soft brow, raised in the middle
    S.ell(H(.168, .118, .006), (.080, .108, .098), k=.06)                                                     # chubby cheek
    S.ell(H(.118, .020, .105), (.108, .115, .108), k=.07)
    S.ell(H(0, .400, .092), (.110, .110, .062), k=.09, both=False)                                             # fills the stop between brow and muzzle
    S.cone(H(.106, .060, .222), H(.112, .036, .246), .060, .050, k=.060)
    S.cone(H(.186, .015, .100), H(.208, -.020, .106), .042, .034, k=.045); S.cone(H(.178, .020, -.004), H(.198, -.010, -.010), .036, .028, k=.045)
    L = g["lip_curve"](); J = g["jaw_curve"]()
    S.chain([(x * .965, f, z + .014, .0180) for x, f, z in L[::4]], k=.026, n=2)
    S.chain([(x * .82, f, z + .014, .017) for x, f, z in L[8::4]], k=.012, n=2)
    S.ell(H(.052, .580, .024), (.024, .032, .020), fwd=(.35, 1, -.45), k=.022)
    S.ell(H(.068, .590, .026), (.018, .020, .0115), fwd=(.40, 1, .45), k=.012, op=1)
    S.sweep([(0, .24, -.082, .124, .060, .06), (0, .35, -.074, .112, .052, .06), (0, .45, -.068, .094, .042, .06), (0, .53, -.074, .074, .036, .06), (0, .575, -.068, .038, .024, .05)], k=.012, op=1)
    # eyes: large and round. assemble.py lets the lids down over them
    c, r, d = g["EYE_C"], g["EYE_R"], g["EYE_DIR"]
    side = unit(np.cross(d, V(0, 0, 1))); up = np.cross(side, d); side = -side if side[1] < 0 else side
    S.ell(c - d * .004, (r * 1.13, r * 1.15, r * 1.12), fwd=side, up=d, k=.050)
    u, v = eye_axes(d)
    S.almond(c + d * r * 1.1, u, v, d, r * .93, r * .78, r * .70, r * 1.0, k=.007)
    S.ell(c, (r * 1.01,) * 3, k=.001, op=1)
    arc = [c + d * r * .62 + (u * np.cos(t) * 1.04 + v * np.sin(t) * .96) * r * 1.30 for t in np.linspace(np.radians(25), np.radians(155), 6)]
    S.chain([(*q, .001) for q in arc], k=0, n=3, op=3, amp=-.0075, w=.0080)
    S.g = 6
    S.chain([(*open_(V(x * .93, f, z - .030 - .012 * np.sin(np.pi * min(1, max(0, (f - .1) / .50))))), .034 + .012 * (1 - f)) for x, f, z in J[::4]], k=.035, n=2)
    S.chain([(*open_(V(x * .965, f, z - .011)), .0155) for x, f, z in J[::4]], k=.022, n=2)
    S.chain([(*open_(V(x * .82, f, z - .013)), .0160) for x, f, z in J[8::4]], k=.012, n=2)
    S.chain([(*open_(V(*q[:3])), q[3]) for q in [(.152, .030, -.046, .066), (.166, .10, -.092, .064), (.160, .19, -.124, .050), (.140, .29, -.126, .045), (.114, .39, -.118, .041)]], k=.045)
    fr = np.array([(0, .06, -.110, .140, .034, .056), (0, .18, -.126, .152, .034, .054), (0, .30, -.134, .138, .030, .048), (0, .41, -.128, .114, .027, .042), (0, .50, -.124, .090, .025, .036), (0, .564, -.116, .056, .022, .030)])
    fr[:, :3] = open_(fr[:, :3]); S.sweep(fr, k=.04, n=12)
    S.ell(open_(V(0, .550, -.134)), (.052, .046, .026), k=.035, both=False)
    S.g = 5
    S.chain([(.190, .168, .004, .028), (*open_(V(.186, .160, -.028)), .030), (*open_(V(.172, .130, -.078)), .036)], k=.030)
    S.xf = None


def eye_axes(d, tilt=-4):
    side = unit(np.cross(d, V(0, 0, 1))); side = -side if side[1] < 0 else side; up = np.cross(side, d); a = np.radians(tilt)
    u = side * np.cos(a) + up * np.sin(a); v = np.cross(d, u); return u, v if v[2] > 0 else -v


# ---- wings and hard parts --------------------------------------------------------------------------------
def wing(g):
    """Thicker fingers and a gentler scallop on the same finger joints. The skin leaves a wider body."""
    old = g["flank_line"]
    def flank_line(v): p = old(v); s = np.clip(np.asarray(v, float), 0, 1); p[:, 0] += .10 * np.sin(np.pi * np.clip(s * 1.05, 0, 1)) ** .8; return p
    g.update(FR=[(a * 1.30, b * 1.35) for a, b in g["FR"]], SCALLOP=[.12, .10, .09, .08], SAG=[.060, .055, .050, .040], flank_line=flank_line)


def nub(base, axis, length, r, bend=V(0, 0, 0)):
    """A blunt bud: rows along a short curved axis that ends in a round tip."""
    a = unit(axis); L = length
    return [(*(base - a * L * .55), r * 1.04), (*(base + a * L * .12), r), (*(base + a * L * .46 + bend * L * .3), r * .86), (*(base + a * L * .74 + bend * L * .65), r * .60), (*(base + a * L * .92 + bend * L * .9), r * .30), (*(base + a * L + bend * L), r * .02)]


def hard(g):
    """Buds instead of horns, bumps instead of spikes, needle teeth, soft claws. Same names, same order, same grids."""
    shape = g["shape"]; H0, spikes0, teeth0, claws0 = g["HORNS"], g["small_spikes"], g["teeth"], g["claws"]; jaw = shape.jaw_open
    HORNS = {"horn_main": (nub(V(.114, .030, .268), V(.12, -.42, .90), .070, .0400, V(.02, -.16, .06)), *H0["horn_main"][1:]),
             "horn_side": (nub(V(.204, -.014, .105), V(.74, -.62, .16), .042, .0235, V(0, -.12, .06)), *H0["horn_side"][1:]),
             "horn_cheek": (nub(V(.194, -.004, -.009), V(.80, -.58, -.10), .030, .0175), *H0["horn_cheek"][1:])}
    def small_spikes():
        rows = {}
        B = spline([(.112, .372, .210), (.158, .348, .218), (.200, .295, .204), (.224, .220, .178)], 10)
        for i, u in enumerate((.10, .36, .62, .90)): p = B[int(u * (len(B) - 1))]; L = (.014, .018, .022, .026)[i]; rows[f"brow{i}"] = bump(p, V(.45, -.45, .75), L, L * .62)
        rows["nose0"] = bump(V(0, .574, .064), V(0, .25, 1), .022, .0145); rows["nose1"] = bump(V(0, .505, .098), V(0, .05, 1), .012, .0095)
        J = spline([(.172, .02, -.090), (.190, .09, -.118), (.180, .18, -.142), (.160, .28, -.148), (.134, .385, -.142)], 10)
        for i, u in enumerate((.02, .22, .44, .66, .88)): p = J[int(u * (len(J) - 1))]; L = (.022, .019, .016, .013, .010)[i]; rows[f"jaw{i}"] = opened(bump(p, V(.70, -.50, -.45), L, L * .62))
        rows["chin0"] = opened(bump(V(.026, .555, -.156), V(.1, -.1, -1), .010, .0080)); rows["chin1"] = opened(bump(V(.042, .500, -.158), V(.1, -.2, -1), .009, .0075))
        return [(n, rows[n], j) for n, _, j in spikes0()]
    bump = lambda p, a, L, r: (lambda a: [(*(p - a * L * .8), r), (*(p + a * L * .30), r * .78), (*(p + a * L), r * .06)])(unit(a))
    opened = lambda rows: [(*jaw(V(*q[:3])), q[3]) for q in rows]
    def teeth():
        """Tooth by tooth the adult's row, slid along the shorter lips."""
        out = []
        up, lo = shape.lip_curve(), shape.jaw_curve(); n = {}
        for name, _, j in teeth0(): n[j] = n.get(j, 0) + 1
        k = {False: 0, True: 0}
        for name, _, j in teeth0():
            C = lo if j else up; i, m = k[j], n[j]; k[j] += 1; s = i / (m - 1); y = (.262 + (.584 - .262) * s ** .92) if not j else (.262 + (.563 - .262) * s ** .92)
            c = V(*[np.interp(y, C[:, 1], C[:, q]) for q in range(3)]); L = .021 * (.75 + .25 * np.sin(i * 2.4) ** 2) * (.75 + .35 * s); r = L * .17 + .0010; z = -1 if not j else 1; a = V(.12, .05, 0)
            p = V(c[0] * .855, c[1] - .003, c[2] - z * -.004); rows = [(*(p + V(0, 0, -z * L * .45)), r), (*p, r), (*(p + a * L + V(0, 0, z * L * .5)), r * .70), (*(p + V(0, -L * .10, z * L)), .0004)]
            out.append((name, opened(rows) if j else rows, j))
        return out
    def spine_rows():
        out = []
        for name, idx in forms.spines():
            c, n, (rx, rt, rb), t = shape.trunk(idx); h = np.interp(idx, [0, 1, 3, 5, 7, 9, 11, 13, 16, 18, 20], [.040, .056, .066, .064, .056, .056, .062, .058, .042, .028, .012]); r = h * .62; p = c + n * rt * 1.0
            out.append((name, [(*(p - n * h * 1.1), r * 1.05), (*(p + n * h * .15), r), (*(p + n * h * .62 + t * h * .12), r * .74), (*(p + n * h * .92 + t * h * .30), r * .36), (*(p + n * h * 1.0 + t * h * .42), .0010)], idx))
        return out
    def claws():
        out = []; T = {t[0]: t for t in shape.toe_specs()}
        for name, _ in claws0():
            if name == "thumb": continue
            _, b, kk, m, t, r = T[name]; d = unit((t - m) * V(1, 1, 0)); f = 1.0 if "dew" not in name else .70; L = (.120 if name[0] == "h" else .110) * f; R = r * .40; lo = -min(.034, t[2] - .006) if "dew" not in name else -.03
            out.append((name, [(*(t - d * .02 + V(0, 0, .012)), R * .92), (*(t + d * (r * .50) + V(0, 0, .014)), R * .90), (*(t + d * (r * .50 + L * .40) + V(0, 0, .008)), R * .68), (*(t + d * (r * .50 + L * .76) + V(0, 0, lo * .45)), R * .38), (*(t + d * (r * .50 + L) + V(0, 0, lo)), .0015)]))
        w = shape.WING["wrist"]; out.append(("thumb", [(*(w + V(.120, -.232, .054)), .032), (*(w + V(.136, -.286, .042)), .029), (*(w + V(.143, -.330, .018)), .018), (*(w + V(.143, -.358, -.012)), .0010)]))
        return out
    g.update(HORNS=HORNS, small_spikes=small_spikes, teeth=teeth, spine_rows=spine_rows, claws=claws,
             TONGUE=[(0, .14, -.095, .070), (0, .24, -.092, .076), (0, .34, -.086, .072), (0, .43, -.080, .062), (0, .505, -.074, .044), (0, .548, -.072, .008)])
