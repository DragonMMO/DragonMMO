"""Dragon anatomy. Metres, facing -Y, feet on z=0, +X is the dragon's left."""
import numpy as np
from field import Sculpt, spline, unit

V = lambda *a: np.array(a, float)

# ---- skeleton landmarks (shared by the sculpt, the parts and the rig) ------------------------------------
TRUNK = np.array([  # y, z, half width, up radius, down radius ; skull joint -> tail tip
    [-3.22, 3.55, .150, .175, .175], [-2.96, 3.53, .150, .175, .185], [-2.64, 3.37, .160, .185, .205],
    [-2.34, 3.08, .180, .20, .23], [-2.06, 2.75, .205, .225, .265], [-1.76, 2.45, .255, .26, .33],
    [-1.38, 2.22, .33, .32, .44], [-0.95, 2.08, .42, .365, .55], [-0.45, 2.03, .465, .36, .56], [0.05, 2.04, .435, .34, .48],
    [0.55, 2.07, .345, .32, .36], [1.00, 2.07, .33, .33, .34], [1.45, 2.01, .325, .325, .35],
    [1.95, 1.88, .265, .285, .30], [2.60, 1.66, .205, .225, .235], [3.40, 1.37, .160, .178, .180],
    [4.30, 1.11, .120, .133, .135], [5.20, 0.95, .086, .098, .10], [6.10, 0.90, .057, .064, .065],
    [6.90, 0.97, .038, .042, .042], [7.36, 1.06, .024, .026, .026]])
_TN = 16
_TS = spline(TRUNK, _TN)


def trunk(i):
    """Centre, up-normal and radii of the trunk at fractional row index i."""
    x = np.clip(i, 0, len(TRUNK) - 1) * _TN
    idx = np.arange(len(_TS))
    row = np.array([np.interp(x, idx, _TS[:, c]) for c in range(5)])
    a = np.array([np.interp(min(x + .5, idx[-1]), idx, _TS[:, c]) - np.interp(max(x - .5, 0), idx, _TS[:, c]) for c in (0, 1)])
    a /= np.linalg.norm(a)
    return V(0, row[0], row[1]), V(0, -a[1], a[0]), row[2:], V(0, a[0], a[1])


def on_trunk(i, ang, frac=1.0):
    """Point at angle ang (0 side, 90 back, -90 belly) and fraction of the local radius."""
    c, n, (rx, rt, rb), _ = trunk(i)
    t = np.radians(ang)
    return c + V(rx * np.cos(t) * frac, 0, 0) + n * ((rt if t > 0 else rb) * np.sin(t) * frac)


FORM = ""                                                        # "Baby" for the hatchling, "Female" for the female: part of the texture names
LEAN, BROW, BOSS = 1.0, 1.0, 1.0                                 # thickness of the limbs, weight of the brow, size of the horn roots
LID, STARE = (-20, 1.04, .42, .52), 1.0                          # eye opening: tilt, half width, up, down in eye radii; how far the lid is lowered
HEAD_ORG, HEAD_S, HEAD_PITCH = V(0, -3.17, 3.57), 1.30, np.radians(17)
JAW_HINGE, JAW_OPEN = V(0, .055, -.045), np.radians(13)
EYE_C, EYE_R = V(.119, .388, .118), .0395
EYE_DIR = unit(V(.87, .46, .10))

ARM = dict(shoulder=V(.44, -1.14, 1.78), elbow=V(.58, -.60, 1.27), wrist=V(.55, -.95, .47), paw=V(.56, -1.12, .150))
LEG = dict(hip=V(.28, 1.28, 1.86), knee=V(.53, .72, 1.23), hock=V(.50, 1.58, .72), foot=V(.55, 1.32, .155))
WING = dict(root=V(.29, -.50, 2.29), elbow=V(1.45, .42, 2.92), wrist=V(3.05, -.72, 3.50))


def head_matrix():
    """Head-local (x, forward, up) in head lengths -> world."""
    c, s = np.cos(HEAD_PITCH), np.sin(HEAD_PITCH)
    R = np.array([[1, 0, 0], [0, -c, -s], [0, -s, c]]) * HEAD_S
    return R, HEAD_ORG, HEAD_S


def head_pt(p):
    R, o, _ = head_matrix()
    return np.asarray(p, float) @ R.T + o


def head_inv(p):
    R, o, s = head_matrix()
    return (np.asarray(p, float) - o) @ (R / s) / s


def jaw_open(p, a=None):
    """Rotate a closed-jaw head-local point about the hinge."""
    a = JAW_OPEN if a is None else a
    p = np.array(p, float)
    c, s = np.cos(a), np.sin(a)
    q = p[..., :3] - JAW_HINGE
    y, z = q[..., 1].copy(), q[..., 2].copy()
    p[..., 1] = JAW_HINGE[1] + c * y + s * z
    p[..., 2] = JAW_HINGE[2] - s * y + c * z
    return p


def toe_specs():
    """(name, base, knuckle, mid, tip, radius) for the left side; the claws and the rig use the same numbers."""
    out = []
    def fan(prefix, c, angs, L, r):
        for i, (a, l) in enumerate(zip(angs, L)):
            d = V(np.sin(np.radians(a)), -np.cos(np.radians(a)), 0)
            out.append((f"{prefix}{i+1}", c + d * .02 + V(0, 0, .02), c + d * l * .46 + V(0, 0, .040), c + d * l * .82 + V(0, 0, -.030),
                        c + d * l * 1.10 + V(0, 0, -.085), r * (1 - .06 * abs(i - 1.3))))
    fan("f_toe", ARM["paw"], (-34, -10, 13, 38), (.33, .39, .39, .33), .066)
    fan("h_toe", LEG["foot"], (-32, -9, 13, 37), (.36, .43, .43, .35), .074)
    c = ARM["paw"]
    out.append(("f_dew", c + V(-.05, .06, .13), c + V(-.12, .06, .10), c + V(-.15, .02, .05), c + V(-.165, -.03, .005), .042))
    c = LEG["foot"]
    out.append(("h_dew", c + V(-.05, .08, .10), c + V(-.10, .13, .05), c + V(-.12, .17, -.01), c + V(-.13, .19, -.06), .042))
    return out


LIPS = [(.146, .235, -.030), (.140, .33, -.056), (.126, .45, -.052), (.112, .57, -.030), (.104, .68, -.030),
        (.100, .78, -.050), (.090, .87, -.060), (.062, .945, -.048), (.032, .978, -.040), (.0, .988, -.040)]
JAWS = [(.138, .22, -.056), (.130, .33, -.080), (.116, .45, -.078), (.103, .57, -.056), (.095, .68, -.054),
        (.090, .78, -.072), (.079, .86, -.080), (.052, .922, -.072), (.026, .948, -.066), (.0, .955, -.066)]


def bend(p, jaw=False):
    """Where a point of the male's head (closed, in head lengths) lies on this one."""
    return np.asarray(p, float)


def lip_curve():
    """Head-local lip line from mouth corner to nose tip (left side): shared by lips, gums and teeth."""
    return spline(LIPS, 12)


def jaw_curve():
    return spline(JAWS, 12)


def build(S=None):
    S = S or Sculpt()
    T = on_trunk
    def line(rows, **kw):  # rows of (trunk index, angle, fraction, radius)
        S.chain([(*T(i, a, f), r) for i, a, f, r in rows], **kw)
    # ==== trunk (group 0) =====================================================================
    S.g = 0
    S.sweep([[0, y, z, a, b, c] for y, z, a, b, c in TRUNK], k=0, n=10)
    line([(.3, 90, .55, .02), (1.5, 90, .88, .035), (4, 90, .90, .045), (7, 90, .92, .06), (10, 90, .92, .055), (13, 90, .92, .045), (17, 90, .85, .02), (19.5, 90, .5, .004)], k=.06, both=False)
    line([(4, 62, .5, .06), (6, 60, .80, .11), (8, 62, .86, .13), (10, 58, .84, .13), (12, 55, .84, .12), (14, 55, .80, .075), (17, 55, .55, .02)], k=.09)
    # neck: strap muscles skull -> shoulder, throat cords, nape
    line([(0, 15, .55, .08), (1.5, 12, .74, .085), (3, 5, .78, .10), (4.5, 0, .80, .125), (5.7, -8, .84, .140), (6.6, -12, .70, .13), (7.4, -14, .50, .08)], k=.09)
    line([(0, -58, .52, .06), (1.5, -55, .74, .072), (3, -55, .78, .09), (4.6, -58, .80, .115), (6, -62, .74, .15), (7, -66, .66, .16)], k=.07)
    line([(.2, 58, .52, .06), (1.6, 55, .76, .075), (3.2, 52, .78, .09), (4.8, 48, .80, .11), (6.2, 42, .82, .14), (7.3, 38, .80, .12)], k=.08)
    # chest keel, pectorals, ribcage, tail base
    line([(5.6, -90, .60, .10), (6.3, -90, .80, .14), (7.2, -90, .88, .15), (8.2, -90, .90, .12), (9.3, -90, .86, .08), (10.3, -90, .7, .03)], k=.14, both=False)
    S.muscle((.10, -1.42, 1.72), (.47, -.98, 1.58), .185, k=.09)
    S.muscle((.12, -1.02, 1.52), (.50, -.72, 1.48), .145, k=.09)
    S.ell((.25, -.35, 1.96), (.27, .62, .42), fwd=(.05, 1, -.02), k=.12)
    line([(11.6, -18, .55, .12), (12.8, -20, .72, .15), (14, -18, .74, .10), (15.5, -10, .66, .05), (17, -5, .4, .01)], k=.09)
    for i in range(7):  # ribs, just visible under the skin
        y = -.52 + i * .145
        S.chain([(.30, y - .06, 2.26, .02), (.50 - .012 * i, y + .02, 2.05, .02), (.50 - .022 * i, y + .11, 1.83 + .008 * i, .02), (.34 - .02 * i, y + .20, 1.64 + .022 * i, .02)],
                k=0, n=4, op=3, amp=.014, w=.035)
    S.cone((.20, .55, 1.78), (.36, .95, 1.66), .13, .17, k=.18)                                          # skin web from belly to thigh

    # ==== front limb (group 1) ================================================================
    S.g = 1
    a = ARM; sh, el, wr, pw = a["shoulder"], a["elbow"], a["wrist"], a["paw"]
    S.cone(sh, el, .165, .110, k=.05)
    S.muscle((.40, -.80, 2.00), el + V(-.01, -.02, .06), .135, k=.06)                               # fills between deltoid and triceps
    S.muscle((.33, -.58, 2.24), sh + V(.02, -.02, -.02), .16, flat=.62, up=(1, 0, 0), k=.08)       # scapula mass
    S.muscle((.36, -.34, 2.04), el + V(-.02, .06, .04), .170, flat=.80, up=(1, 0, 0), k=.07)       # triceps long head
    S.muscle((.48, -.76, 1.98), el + V(.03, .05, .02), .128, flat=.75, up=(1, 0, 0), k=.06)       # triceps lateral head
    S.muscle((.44, -1.12, 2.06), (.56, -.88, 1.42), .150, flat=.70, up=(1, 0, 0), k=.09)          # deltoid
    S.muscle(sh + V(.0, -.05, -.02), el + V(.01, -.12, -.04), .108, k=.08)                         # biceps
    S.cone(el + V(0, .055, .03), el + V(0, .02, -.08), .07, .06, k=.06)                             # olecranon
    S.cone(el, wr, .104, .074, k=.06)
    S.muscle(el + V(.035, -.08, .04), wr + V(.02, -.03, .16), .110, k=.05)                          # extensors
    S.muscle(el + V(-.03, .03, .02), wr + V(-.01, .04, .18), .100, k=.05)                           # flexors
    S.cone(wr + V(0, .045, .14), wr + V(0, .05, -.02), .034, .042, k=.05)
    S.ell(wr + V(0, -.01, .0), (.088, .078, .075), k=.04)
    S.cone(wr, pw + V(0, .02, .03), .075, .090, k=.05)
    S.ell(pw + V(0, .02, -.02), (.130, .140, .085), k=.06)
    S.ell(pw + V(0, .075, -.080), (.090, .080, .055), k=.04)                                        # heel pad

    # ==== hind limb (group 2) =================================================================
    S.g = 2
    l = LEG; hp, kn, hk, ft = l["hip"], l["knee"], l["hock"], l["foot"]
    S.cone(hp, kn, .22, .120, k=.06)
    S.muscle((.20, 1.50, 2.12), kn + V(.02, .17, .16), .245, flat=.72, up=(1, 0, 0), k=.09)         # biceps femoris
    S.muscle((.27, 1.02, 2.06), kn + V(.01, .08, .10), .200, flat=.80, up=(1, 0, 0), k=.08)         # quadriceps
    S.muscle((.22, 1.74, 1.88), kn + V(.02, .28, .0), .165, flat=.75, up=(1, 0, 0), k=.07)          # hamstring
    S.muscle((.44, 1.00, 1.88), kn + V(.02, .08, .10), .125, flat=.72, up=(1, 0, 0), k=.07)          # vastus
    S.cone((.32, .90, 1.80), kn + V(-.01, .06, .05), .15, .085, k=.14)                                  # front of the thigh into the knee
    S.ell(kn + V(.0, .01, -.03), (.092, .088, .13), k=.10)
    S.cone(kn, hk, .128, .074, k=.09)
    S.muscle(kn + V(.01, .13, .08), hk + V(0, -.20, .17), .142, flat=.88, k=.07)                    # calf
    S.muscle(kn + V(.03, .02, -.04), hk + V(.01, -.18, -.02), .092, k=.05)                          # shin muscle
    S.cone(hk + V(0, -.34, .26), hk + V(0, .05, .03), .045, .040, k=.05)                            # achilles
    S.ell(hk + V(0, .03, 0), (.066, .078, .080), k=.05)
    S.cone(hk, ft + V(0, .02, .05), .076, .094, k=.05)
    S.cone(hk + V(0, .05, -.02), ft + V(0, .12, .08), .035, .035, k=.05)
    S.ell(ft + V(0, .02, -.01), (.140, .155, .095), k=.06)
    S.ell(ft + V(0, .09, -.080), (.095, .085, .055), k=.04)

    # ==== toes, one group each so they never web together =====================================
    for i, (name, b, kk, m, t, r) in enumerate(toe_specs()):
        S.g = 10 + i
        S.cone(b, kk, r * .95, r * 1.0, k=.03)
        S.cone(kk, m, r * .90, r * .78, k=.02)
        S.cone(m, t, r * .82, r * .62, k=.02)
        S.ell(kk + V(0, 0, r * .36), (r * .62, r * .75, r * .75), k=.025)
        S.ell(m + V(0, 0, r * .30), (r * .54, r * .6, r * .62), k=.025)
        S.ell(t + V(0, 0, r * .16), (r * .62, r * .5, r * .60), k=.02)                               # cuticle
        S.ell((m + t) / 2 + V(0, 0, -r * .28), (r * .68, r * .95, r * .52), k=.03)                  # toe pad
        S.g = 1 if name[0] == "f" else 2
        S.merge(10 + i, .035)

    # ==== wing arm (group 3) ==================================================================
    S.g = 3
    rt, we, ww = WING["root"], WING["elbow"], WING["wrist"]
    S.cone(rt, we, .155, .088, k=.06)
    S.muscle((.22, -.94, 2.20), rt + (we - rt) * .44 + V(0, -.03, .0), .165, flat=.95, k=.09)        # front wing muscle
    S.muscle((.24, .12, 2.22), rt + (we - rt) * .52 + V(0, .02, 0), .155, flat=.95, k=.09)           # rear wing muscle
    S.muscle((.27, -.17, 2.27), rt + (we - rt) * .46 + V(0, .02, -.01), .150, flat=1.15, k=.10)     # closes the gap between these two, or a folded wing has a hole
    S.muscle(rt + (we - rt) * .12 + V(0, 0, .05), we + V(-.10, -.06, .02), .130, k=.05)
    S.muscle(rt + (we - rt) * .25 + V(0, .08, -.05), we + V(-.02, .04, 0), .105, k=.05)
    S.ell(we + V(.01, .05, 0), (.088, .080, .080), k=.05)
    S.cone(we, ww, .086, .058, k=.05)
    S.muscle(we + V(.04, -.06, .02), we + (ww - we) * .62, .095, k=.04)
    S.muscle(we + V(.05, .02, -.03), we + (ww - we) * .55 + V(0, .03, 0), .085, k=.04)
    S.ell(ww, (.095, .085, .070), fwd=ww - we, k=.05)
    S.cone(ww + V(-.02, .055, -.015), ww + V(.068, -.022, .0), .074, .072, k=.035)                   # knuckle ridge the fingers grow from
    S.cone(ww + V(.0, -.02, .02), ww + V(.10, -.17, .07), .048, .036, k=.05)                         # thumb
    S.cone(ww + V(.10, -.17, .07), ww + V(.13, -.26, .045), .038, .028, k=.02)

    head(S)

    # ==== assemble ============================================================================
    S.g = 0
    S.merge(1, .13); S.merge(2, .13); S.merge(3, .14)
    S.merge(5, .07); S.merge(6, .040)
    # skin folds where limbs crease
    S.chain([(.30, -1.52, 2.24, .01), (.40, -1.40, 1.98, .01), (.40, -1.34, 1.68, .01)], k=0, n=4, op=3, amp=-.008, w=.04)
    S.chain([(.34, .50, 2.12, .01), (.42, .60, 1.88, .01), (.45, .64, 1.62, .01)], k=0, n=4, op=3, amp=-.008, w=.04)
    return S.compile()


def head(S):
    S.xf = head_matrix()
    H = lambda *a: V(*a)
    # ---- upper skull (group 5)
    S.g = 5
    S.sweep([(0, -.06, .060, .125, .130, .13), (0, .08, .074, .158, .148, .12), (0, .22, .080, .166, .146, .115),
             (0, .36, .072, .146, .130, .108), (0, .50, .056, .122, .108, .095), (0, .64, .046, .110, .094, .085),
             (0, .76, .040, .106, .090, .086), (0, .86, .032, .096, .084, .086), (0, .93, .016, .078, .064, .066), (0, .968, -.004, .052, .044, .040)], k=.0, n=8)
    S.chain([(.108, .50, .050, .038), (.096, .64, .040, .036), (.088, .76, .034, .038), (.074, .865, .026, .040)], k=.04)          # squares off the snout
    S.chain([(.124, .28, .010, .036), (.118, .38, .000, .038), (.104, .50, -.002, .036), (.092, .62, .000, .034), (.082, .76, -.010, .034), (.066, .87, -.018, .034), (.030, .940, -.012, .034)], k=.035)  # maxilla wall down to the lip
    S.chain([(.034, .46, .172, .022), (.043, .56, .148, .023), (.049, .68, .129, .023), (.050, .79, .119, .024), (.042, .88, .100, .023), (.022, .945, .058, .020)], k=.020)   # nasal ridges
    S.chain([(0, .26, .222, .03), (0, .42, .184, .028), (0, .56, .146, .024)], k=.05, both=False)
    S.chain([(0, .78, .098, .030), (0, .875, .070, .040), (0, .932, .022, .044), (0, .944, -.016, .038)], k=.055, both=False)                                                                  # nose boss
    # brow: heavy ridge that overhangs the eye and runs into the horn base
    S.chain([(x, y, z - .030 * (1 - BROW), r * BROW) for x, y, z, r in ((.060, .640, .118, .012), (.082, .560, .134, .019), (.114, .500, .156, .026), (.143, .430, .177, .031), (.156, .345, .194, .034), (.150, .250, .203, .038), (.122, .150, .208, .048))], k=.024)
    # cheekbone and jaw muscle
    S.chain([(.104, .560, .040, .016), (.134, .440, .050, .028), (.158, .320, .058, .036), (.168, .205, .050, .043), (.158, .100, .035, .050)], k=.034)
    S.ell(H(.132, .090, .005), (.064, .120, .115), k=.05)
    S.ell(H(.085, .015, .115), (.085, .10, .090), k=.06)
    # horn bosses
    S.cone(H(.094, .150, .180), H(.114, .035, .236), .066 * BOSS, .054 * BOSS, k=.04)
    S.cone(H(.140, .070, .090), H(.182, -.015, .106), .044 * BOSS, .034 * BOSS, k=.035)
    S.cone(H(.150, .060, -.010), H(.190, -.005, -.025), .038 * BOSS, .028 * BOSS, k=.03)
    S.ell(H(.118, .310, .160), (.034, .055, .040), k=.03)                                                                            # fills the corner behind the eye
    # hollows: in front of the eye, behind it, along the cheek
    S.ell(H(.128, .575, .096), (.020, .080, .022), fwd=(-.18, 1, -.12), k=.035, op=1)
    S.ell(H(.190, .215, .126), (.026, .058, .026), k=.040, op=1)
    # upper lip: rolled edge along the lip curve
    L = spline(LIPS, 12)
    S.chain([(x * .965, f, z + .013, .0165) for x, f, z in L[::4]], k=.022, n=2)
    S.chain([(x * .80, f, z + .012, .016) for x, f, z in L[8::4]], k=.012, n=2)                                                     # gum
    # nostrils
    S.ell(H(.056, .895, .068), (.030, .050, .026), fwd=(.25, 1, -.55), k=.022)
    S.ell(H(.082, .905, .066), (.026, .031, .0165), fwd=(.30, 1, .45), k=.014, op=1)
    S.chain([(.118, .640, .030, .001), (.128, .540, .022, .001), (.150, .420, .008, .001), (.160, .300, -.004, .001)], k=0, n=4, op=3, amp=-.006, w=.013)
    # vaulted palate
    S.sweep([(0, .28, -.070, .085, .060, .06), (0, .50, -.055, .076, .054, .06), (0, .70, -.050, .064, .046, .06), (0, .84, -.058, .054, .040, .06), (0, .92, -.050, .030, .026, .05)], k=.012, op=1)
    # ---- eyes: mound, then an almond opening onto the eyeball
    S.plain = True
    c, r, d = EYE_C, EYE_R, EYE_DIR
    side = unit(np.cross(d, V(0, 0, 1))); up = np.cross(side, d)
    if side[1] < 0: side = -side
    S.ell(c - d * .002, (r * 1.32, r * 1.75, r * 1.30), fwd=side, up=d, k=.034)
    tilt = np.radians(LID[0])
    u = side * np.cos(tilt) + up * np.sin(tilt); v = np.cross(d, u); v = v if v[2] > 0 else -v
    S.almond(c + d * r * 1.1 - v * .003, u, v, d, r * LID[1], r * LID[2], r * LID[3], r * 1.0, k=.006)
    S.ell(c, (r * 1.01,) * 3, k=.001, op=1)
    for off, amp in ((1.38, -.0045), (1.72, -.0030)):  # lid creases
        arc = [c + d * r * .75 + (u * np.cos(t) * 1.12 + v * np.sin(t) * .92) * r * off for t in np.linspace(np.radians(200), np.radians(340), 6)]
        S.chain([(*q, .001) for q in arc], k=0, n=3, op=3, amp=amp, w=.0055)
    S.plain = False
    # ---- lower jaw (group 6), authored closed then swung open
    S.g = 6
    J = spline(JAWS, 12)
    side_rows = [(x * .93, f, z - .036 - .016 * np.sin(np.pi * min(1, max(0, (f - .1) / .75))), .034 + .012 * (1 - f)) for x, f, z in J[::4]]
    S.chain([tuple(jaw_open(V(*q[:3]))) + (q[3],) for q in side_rows], k=.03, n=2)
    S.chain([tuple(jaw_open(V(x * .965, f, z - .010))) + (.0140,) for x, f, z in J[::4]], k=.02, n=2)                               # lower lip
    S.chain([tuple(jaw_open(V(x * .80, f, z - .012))) + (.0150,) for x, f, z in J[8::4]], k=.012, n=2)                              # gum
    ram = [(.130, .030, -.050, .060), (.138, .11, -.110, .064), (.130, .23, -.138, .056), (.112, .38, -.138, .046), (.094, .55, -.118, .038)]
    S.chain([tuple(jaw_open(V(*q[:3]))) + (q[3],) for q in ram], k=.04)
    fr = np.array([(0, .06, -.130, .115, .030, .055), (0, .22, -.142, .118, .030, .055), (0, .42, -.138, .102, .026, .050), (0, .62, -.116, .086, .024, .044), (0, .78, -.112, .068, .022, .034), (0, .90, -.102, .044, .020, .028)])
    fr[:, :3] = jaw_open(fr[:, :3])
    S.sweep(fr, k=.035, n=6)
    S.ell(jaw_open(V(0, .885, -.132)), (.044, .050, .024), k=.03, both=False)                                                       # chin
    # cheek skin bridging the mouth corner
    S.g = 5
    S.chain([(.142, .205, -.010, .022), tuple(jaw_open(V(.140, .200, -.040))) + (.024,), tuple(jaw_open(V(.132, .17, -.09))) + (.03,)], k=.03)
    S.xf = None


def bounds():
    return (-3.5, -5.0, -.05), (3.5, 7.6, 4.1)

import forms  # noqa: E402  the hatchling and the female replace what differs, when DRAGON_FORM says so
forms.swap(globals(), "anatomy")
