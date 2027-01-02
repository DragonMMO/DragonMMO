"""How dragons of one species can differ: named shapes that move the finished mesh, and pieces such as horns and spines that
the game grows itself. blender -b -P looks.py -- [folder with Dragon.glb]

A shape is a function from points on the grown male to how far they move. All corners, joints and pieces follow the same
function, so any shapes can be added up in any amount. To add one, write a function with @shape here and a trait of the same
name in ontology/data/dragon/traits.jsonld. Writes DragonLooks.bin, which `tools dragon` packs into the game's model."""
import json, os, struct, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np
import forms, parts, regions, rig, shape, wings
from field import unit, spline
from shape import ARM, LEG, TRUNK, WING, head_inv, head_pt, jaw_open, on_trunk, trunk

V = lambda *a: np.array(a, float)
ss = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - a) / (b - a), 0, 1))
bump = lambda x, w: np.exp(-(x / w) ** 2)
GAME = lambda v: np.stack([-v[..., 0], v[..., 2], v[..., 1]], -1)     # from here (x left, y back, z up) to the game (x right, y up, z back)
SHAPES = []                                                      # (name, share that a hatchling has of it, what, function)


def shape_of(what, young):
    """what: trunk, limbs, head, eye, wing or arm. The function gets the points that belong to it."""
    def add(f): SHAPES.append((f.__name__, young, what, f)); return f
    return add


# ---- trunk: functions of P (points), i (row on the trunk), a (angle: 0 side, 90 back), c (middle of the trunk there) ----------------
def around(P, c): return P - c                                   # out of the middle of the trunk


@shape_of("trunk", .6)
def girth(P, i, a, c): return around(P, c) * (.24 * ss(5.4, 8.5, i) * ss(15.5, 12.5, i))[:, None]


@shape_of("trunk", .5)
def chest(P, i, a, c):
    """A deep keel in front and a narrow waist behind it, as a greyhound has."""
    low = ss(10, -50, a); return around(P, c) * ((.30 * bump(i - 7.4, 1.5) - .20 * bump(i - 11.3, 1.3)) * low)[:, None] + around(P, c) * V(1, 0, 0) * (-.10 * bump(i - 11.2, 1.2))[:, None]


@shape_of("trunk", .4)
def shoulders(P, i, a, c): return np.outer(.20 * bump(i - 7.2, 1.35) * ss(-5, 70, a), V(0, 0, 1)) + around(P, c) * V(1, 0, 0) * (.12 * bump(i - 7.2, 1.2))[:, None]


@shape_of("trunk", .7)
def neck_thickness(P, i, a, c): return around(P, c) * (.30 * ss(-.2, 1.6, i) * ss(7.0, 4.6, i))[:, None]


@shape_of("trunk", .8)
def neck_length(P, i, a, c):
    b = trunk(6.6)[0]; return .30 * (c - b) * (i < 6.6)[:, None] * ss(6.6, 5.2, i)[:, None] ** .5


@shape_of("trunk", .8)
def tail_length(P, i, a, c):
    b = trunk(11.9)[0]; return .30 * (c - b) * V(1, 1, .8) * (i > 11.9)[:, None] * ss(11.9, 14.0, i)[:, None] ** .5


@shape_of("trunk", .7)
def tail_thickness(P, i, a, c): return around(P, c) * (.40 * ss(11.0, 14.2, i) * ss(20.8, 18.0, i))[:, None]


@shape_of("trunk", .3)
def throat(P, i, a, c):
    """Loose skin that hangs from the jaw to the chest."""
    k = .5 + .5 * np.sin(i * 5.0); return np.outer(-(.20 * bump(i - 1.7, 1.5) * (1 + .10 * k)) * ss(-35, -78, a), V(0, .35, 1)) - np.outer(P[:, 0] * .35 * bump(i - 1.7, 1.5) * ss(-35, -78, a), V(1, 0, 0))


@shape_of("trunk", .2)
def tail_club(P, i, a, c):
    """A heavy knob of bone at the end of the tail."""
    d = P - c; r = np.linalg.norm(d, axis=1); out = d / np.maximum(r, 1e-6)[:, None]; k = bump(i - 19.35, .62); lump = 1 + .16 * np.sin(np.radians(a) * 3 + 1) * np.sin(i * 9)
    return out * (.170 * k * lump * V(1.25, 1, .85)[None].repeat(len(P), 0).T).T + around(P, c) * (.85 * ss(14.6, 18.2, i) * ss(20.0, 19.0, i))[:, None]      # no thread carries a club


# ---- more of the trunk: how a neck, a back and a tail are built --------------------------------------------------------------------
def tall(P, c): return (P - c) * V(0, 1, 1)                      # the part of that which is not to the side
def wide(P, c): return (P - c) * V(1, 0, 0)


@shape_of("trunk", .6)
def neck_taper(P, i, a, c):
    """Broad at the chest and thin behind the head, or the other way around."""
    return around(P, c) * ((.42 * bump(i - 5.9, 1.3) - .24 * bump(i - 1.5, 1.5)) * ss(-.3, .8, i))[:, None]


@shape_of("trunk", .6)
def neck_depth(P, i, a, c):
    """Deep and narrow as that of a horse, or broad and flat."""
    k = ss(-.1, 1.4, i) * ss(7.0, 5.0, i); return wide(P, c) * (-.28 * k)[:, None] + tall(P, c) * (.34 * k)[:, None]


@shape_of("trunk", .3)
def hood(P, i, a, c):
    """Ribs that spread the skin of the neck on both sides, as those of a cobra."""
    k = np.exp(-np.abs((i - 2.5) / 1.55) ** 2.6); e = np.abs(np.cos(np.radians(a))); return np.outer(k * .46 * e ** 2.2 * ss(0, .05, P[:, 0]), V(1, .10, -.06)) - tall(P, c) * (.20 * k)[:, None]


@shape_of("trunk", .4)
def nape(P, i, a, c):
    """A high arch of muscle over the neck, as a stallion has."""
    return np.outer(.27 * np.exp(-np.abs((i - 3.0) / 2.2) ** 2.4) * ss(15, 85, a), V(0, -.25, 1)) - wide(P, c) * (.12 * bump(i - 3.0, 1.8) * ss(20, 80, a))[:, None]


@shape_of("trunk", .4)
def gullet(P, i, a, c):
    """A round pouch under the jaw and the upper neck."""
    k = np.exp(-np.abs((i - 2.1) / 1.25) ** 2.5) * ss(12, -55, a); return np.outer(.34 * k, V(0, -.30, -1)) + wide(P, c) * (.38 * k)[:, None]


@shape_of("trunk", .5)
def back_arch(P, i, a, c): return np.outer(.30 * np.exp(-np.abs((i - 9.9) / 1.9) ** 2.2), V(0, 0, 1))


@shape_of("trunk", .9)
def belly(P, i, a, c):
    k = np.exp(-np.abs((i - 9.9) / 1.9) ** 2.2); return np.outer(-.38 * k * ss(5, -75, a), V(0, 0, 1)) + wide(P, c) * (.42 * k * ss(40, -20, a))[:, None]


@shape_of("trunk", .5)
def hips(P, i, a, c):
    """Broad haunches."""
    k = bump(i - 12.0, np.where(i < 12, 1.35, 2.6)); return wide(P, c) * (.48 * k)[:, None] + np.outer(.13 * k * ss(10, 80, a), V(0, 0, 1))      # the tail takes up their width slowly


@shape_of("trunk", .2)
def gaunt(P, i, a, c):
    """Skin and bones: ribs that one can count, hollow flanks, and a spine that stands out."""
    ribs = np.sin((P[:, 1] + .30 * P[:, 2]) * 2 * np.pi / .205) * .030 * ss(6.7, 7.5, i) * ss(10.7, 9.9, i) * ss(-62, -35, a) * ss(66, 40, a)
    d = P - c; out = d / np.maximum(np.linalg.norm(d, axis=1), 1e-6)[:, None]; side = ss(-75, -20, a) * ss(80, 45, a)
    return out * (ribs - .165 * bump(i - 11.1, .95) * side - .050 * bump(i - 6.0, 1.0) * side - .030 * ss(.8, 2, i) * ss(6, 4.5, i) * side - .030 * ss(12.3, 13.5, i) * ss(19, 15, i) * side)[:, None] - wide(P, c) * (.14 * ss(6.5, 7.5, i) * ss(12.5, 11, i) * ss(35, 70, a))[:, None]


@shape_of("trunk", .6)
def tail_taper(P, i, a, c):
    """Heavy at its root and thin as a whip behind, or as thick all the way to a blunt end. It changes evenly along the whole
    tail: where that happens within a short piece, the tail looks like a sack with a thread behind it."""
    return around(P, c) * (ss(10.8, 12.8, i) * (.20 - .56 * np.clip((i - 12.8) / 6.7, 0, 1)))[:, None]


@shape_of("trunk", .8)
def tail_bulge(P, i, a, c):
    """A tail that is thickest in its middle, where some geckos keep their fat."""
    return around(P, c) * (.66 * np.exp(-np.abs((i - 15.2) / np.where(i < 15.2, 1.7, 3.3)) ** 2.3) - .08 * bump(i - 12.8, .8))[:, None]


@shape_of("trunk", .5)
def tail_depth(P, i, a, c):
    """High and narrow as the tail of a crocodile, or broad and flat."""
    k = ss(12.0, 15.2, i) * ss(20.8, 18.6, i); return tall(P, c) * (.60 * k)[:, None] - wide(P, c) * (.30 * k)[:, None]


# ---- limbs ------------------------------------------------------------------------------------------------------------------------
def off_axis(P, J):
    """From the bones of a limb to each point."""
    best = np.full(len(P), 9.0); d = np.zeros_like(P)
    for a, b in zip(J[:-1], J[1:]):
        t = np.clip((P - a) @ (b - a) / ((b - a) @ (b - a)), 0, 1); q = P - a - t[:, None] * (b - a); l = np.linalg.norm(q, axis=1); m = l < best; best[m] = l[m]; d[m] = q[m]
    return d


@shape_of("limbs", .5)
def limb_thickness(P, fore):
    J = [ARM[k] for k in ("shoulder", "elbow", "wrist", "paw")] if fore else [LEG[k] for k in ("hip", "knee", "hock", "foot")]
    return off_axis(P, J) * V(1, 1, .4) * (.30 * ss(.10, .55, P[:, 2]) * ss(2.3, 1.7, P[:, 2]))[:, None]


@shape_of("limbs", .4)
def paws(P, fore):
    """Broad paws with long toes. They stay flat on the ground."""
    c = (ARM["paw"] if fore else LEG["foot"]) * V(1, 1, 0); return (P - c) * V(1, 1, 0) * (.30 * ss(.60, .26, P[:, 2]))[:, None]


@shape_of("limbs", 1.)
def leg_length(P, fore):
    """Longer legs reach farther down. The game lifts the body by as much, so paws stay where they are."""
    top = (ARM["shoulder"] if fore else LEG["hip"])[2]; return np.outer(-.36 * np.clip((top - P[:, 2]) / (top - .42), 0, 1), V(0, 0, 1))


@shape_of("limbs", .8)
def fore_legs(P, fore):
    """Front legs that are longer than the hind ones. The back of such a dragon slopes."""
    return leg_length(P, fore) * (1.0 if fore else 0.0)


@shape_of("limbs", .4)
def haunches(P, fore):
    """Thick muscles at the top of the legs."""
    J = [ARM[k] for k in ("shoulder", "elbow", "wrist")] if fore else [LEG[k] for k in ("hip", "knee", "hock")]; mid = (J[0] + J[1])[2] / 2
    return off_axis(P, J) * V(1.15, .8, .3) * (.52 * np.exp(-((P[:, 2] - mid) / .36) ** 2))[:, None]


@shape_of("limbs", .5)
def shanks(P, fore):
    """Thick from the elbow and the knee down, as if it wore boots."""
    J = [ARM[k] for k in ("elbow", "wrist", "paw")] if fore else [LEG[k] for k in ("knee", "hock", "foot")]
    return off_axis(P, J) * V(1, 1, .2) * (.50 * ss(.20, .42, P[:, 2]) * ss(1.25, .85, P[:, 2]))[:, None]


@shape_of("limbs", .3)
def toes(P, fore):
    """Long toes that stand apart, or short ones."""
    c = (ARM["paw"] if fore else LEG["foot"]) * V(1, 1, 0); d = (P - c) * V(1, 1, 0); return d * (.34 * ss(.13, .30, np.linalg.norm(d, axis=1)) * ss(.34, .24, P[:, 2]))[:, None]


# ---- head: closed jaws, in head lengths. h: x across, y from the joint to the nose, z up. jaw: 1 on the lower jaw ------------------
LIP = -.045                                                      # height of the closed mouth
EYE, EYE_R = shape.EYE_C, shape.EYE_R


@shape_of("head", .55)
def snout_length(h, jaw): return np.outer((h[:, 1] - .44) * .42 * ss(.44, .62, h[:, 1]), V(0, 1, 0))


@shape_of("head", .5)
def snout_width(h, jaw): return np.outer(h[:, 0] * .42 * ss(.42, .74, h[:, 1]), V(1, 0, 0))


@shape_of("head", .5)
def snout_depth(h, jaw): return np.outer((h[:, 2] - LIP) * .42 * ss(.42, .74, h[:, 1]), V(0, 0, 1))


@shape_of("head", .4)
def snout_bend(h, jaw):
    """More of it bows the snout down, as an eagle's, and less turns it up."""
    t = np.clip((h[:, 1] - .42) / .55, 0, 1.4); return np.stack([0 * t, -.035 * t ** 2, -.135 * t ** 2.2], 1)


@shape_of("head", .3)
def beak(h, jaw):
    """The tip of the upper jaw hangs over the lower one."""
    k = ss(.84, 1.0, h[:, 1]) * (1 - jaw) * ss(.12, .0, h[:, 2]); m = ss(.80, .95, h[:, 1]); return np.stack([-h[:, 0] * .30 * m, .055 * k - .030 * m * jaw, -.085 * k], 1)


@shape_of("head", .5)
def skull_width(h, jaw): return np.outer(h[:, 0] * .26 * ss(.62, .36, h[:, 1]) * ss(-.22, .02, h[:, 1]), V(1, 0, 0))


@shape_of("head", .3)
def crown(h, jaw):
    """A high helmet of bone behind the eyes."""
    k = bump(h[:, 1] - .10, .19) * ss(.04, .20, h[:, 2]) * (1 - jaw); return np.stack([-h[:, 0] * .22 * k, -.07 * k, .150 * k], 1)


@shape_of("head", .3)
def brow(h, jaw):
    """Thick ridges that stand out over the eyes."""
    L = spline([(.06, .64, .118), (.114, .50, .156), (.150, .37, .190), (.140, .22, .205), (.12, .12, .205)], 8); q = np.abs(h) * V(1, 0, 0) + h * V(0, 1, 1)
    d = np.min([np.linalg.norm(q - p, axis=1) for p in L], 0); k = bump(d, .042) * (1 - jaw) * ss(.0, .06, h[:, 2]); return np.stack([np.sign(h[:, 0]) * .042 * k, .012 * k, .040 * k], 1)


@shape_of("head", .5)
def cheeks(h, jaw):
    """Wide jaw muscles and a broad corner of the jaw."""
    k = bump(h[:, 1] - .13, .17) * bump(h[:, 2] + .06, .13); return np.stack([np.sign(h[:, 0]) * .072 * k * ss(.03, .10, np.abs(h[:, 0])), -.02 * k, -.018 * k], 1)


@shape_of("head", .4)
def jaw_depth(h, jaw): return np.outer(-.085 * jaw * ss(-.06, -.12, h[:, 2]) * ss(-.05, .20, h[:, 1]) * (1 - .45 * ss(.45, .95, h[:, 1])), V(0, 0, 1))


@shape_of("head", .3)
def chin(h, jaw):
    k = jaw * bump(h[:, 1] - .90, .11) * ss(-.055, -.11, h[:, 2]); return np.stack([h[:, 0] * .25 * k, .045 * k, -.085 * k], 1)


@shape_of("head", .3)
def nose_bump(h, jaw):
    """A round boss of bone on the nose."""
    k = bump(h[:, 1] - .80, .095) * ss(.03, .10, h[:, 2]) * (1 - jaw); return np.stack([h[:, 0] * .10 * k, 0 * k, .085 * k], 1)


@shape_of("head", .2)
def nose_ridge(h, jaw):
    """A thin keel along the top of the snout."""
    k = ss(.40, .60, h[:, 1]) * ss(.97, .82, h[:, 1]) * ss(.045, .006, np.abs(h[:, 0])) * ss(.05, .10, h[:, 2]) * (1 - jaw); return np.stack([-h[:, 0] * .5 * k, 0 * k, .075 * k], 1)


@shape_of("head", .5)
def skull_height(h, jaw):
    """A high and narrow head, or one as flat as that of a crocodile."""
    up = h[:, 2] - LIP; up = np.where(up > 0, .16 * np.tanh(up / .16), up)                                    # above the eyes all goes by the same, so horns stay on
    return np.outer(up * .52 * ss(-.40, -.16, h[:, 1]), V(0, 0, 1))


@shape_of("head", .4)
def nose_width(h, jaw):
    """A broad end of the snout, or a pinched one."""
    k = np.exp(-np.abs((h[:, 1] - .90) / .13) ** 2.4); return np.stack([h[:, 0] * .62 * k, 0 * k, (h[:, 2] - LIP) * .16 * k], 1)


@shape_of("head", .2)
def snout_notch(h, jaw):
    """A narrow place behind the nose."""
    k = bump(h[:, 1] - .725, .075); return np.stack([-h[:, 0] * .34 * k, 0 * k, -(h[:, 2] - LIP) * .30 * k * np.where(h[:, 2] > LIP, 1, .5)], 1)


@shape_of("head", .3)
def underbite(h, jaw):
    """The lower jaw reaches over the upper one, or stays behind it."""
    k = jaw * ss(.45, .95, h[:, 1]); return np.stack([h[:, 0] * .10 * k, .085 * k, .012 * k], 1)


@shape_of("head", .5)
def profile(h, jaw):
    """The line from brow to nose bulges, or is hollow."""
    k = bump(h[:, 1] - .62, .15) * ss(.0, .09, h[:, 2]) * (1 - jaw); return np.stack([-h[:, 0] * .10 * k, 0 * k, .072 * k], 1)


@shape_of("head", .3)
def casque(h, jaw):
    """The back of the skull is drawn out behind and up, as that of a chameleon. Horns ride on it."""
    k = ss(.44, .09, h[:, 1]) * ss(-.31, -.19, h[:, 1]) * ss(-.06, .11, h[:, 2]) * (1 - jaw); return np.stack([h[:, 0] * .24 * k, -.155 * k, .135 * k], 1)


@shape_of("eye", .5)
def eye_size(h, jaw):
    d = h - EYE; r = np.linalg.norm(d, axis=1) / EYE_R; return d * (.26 * ss(2.4, 1.15, r))[:, None]


@shape_of("head", .6)
def head_size(h, jaw): return h * .18 * ss(-.35, .05, h[:, 1])[:, None]


# ---- wings: other fingers for the same sheet ---------------------------------------------------------------------------------------
WR = WING["wrist"]
LONG = [[(3.15, .30, 3.57), (3.20, 1.05, 3.46), (3.10, 1.95, 3.20)], [(4.05, .10, 3.86), (4.80, .85, 3.82), (5.15, 1.75, 3.52)], [(4.75, -.25, 4.10), (6.15, .25, 4.18), (7.25, 1.25, 3.90)], [(5.10, -.88, 4.28), (7.25, -.55, 4.52), (9.30, .75, 4.20)]]
BROAD = [[(3.10, 1.20, 3.62), (2.98, 2.90, 3.36), (2.70, 4.50, 2.76)], [(3.85, 1.10, 3.90), (4.35, 2.70, 3.78), (4.50, 4.35, 3.18)], [(4.45, .52, 4.16), (5.55, 1.66, 4.14), (6.18, 3.22, 3.62)], [(4.68, -.55, 4.36), (6.05, .02, 4.46), (7.12, 1.10, 4.10)]]


def winged(**kw):
    """The wing, its joints and its fingertips with other numbers in wings.py."""
    arm = kw.pop("ARM", None); old = {k: getattr(wings, k) for k in (*kw, "EL", "WR", "FINGERS")}; bones = dict(WING)
    try:
        for k, v in kw.items(): setattr(wings, k, v)
        if arm: wings.FINGERS = [F + arm["wrist"] - wings.WR for F in wings.FINGERS]; wings.EL, wings.WR = arm["elbow"], arm["wrist"]; WING.update(arm)
        return wings.build()["v"], rig.bone_table(), [np.array(r)[:, :3] for _, r, _ in wings.tip_claws()]
    finally:
        WING.update(bones); [setattr(wings, k, v) for k, v in old.items()]


def fingers(tips): return [np.array([wings.FINGERS[i][0], *tips[i]]) for i in range(4)]


@shape_of("wing", .8)
def wing_length(): return dict(FINGERS=fingers(LONG), SCALLOP=[.12, .13, .12, .10])


@shape_of("wing", .8)
def wing_breadth(): return dict(FINGERS=fingers(BROAD))


@shape_of("wing", .8)
def wing_scallops(): return dict(SCALLOP=[.32, .29, .28, .26], FR=[(a, b * 1.25) for a, b in wings.FR])


@shape_of("wing", .8)
def wing_size(): return dict(FINGERS=[WR + (F - WR) * 1.24 for F in wings.FINGERS])


HOOK = [[(3.22, .95, 3.62), (3.24, 2.15, 3.40), (3.05, 3.10, 2.95)], [(3.98, .72, 3.90), (4.66, 1.85, 3.74), (4.72, 3.20, 3.16)], [(4.62, .10, 4.12), (5.98, .95, 4.06), (6.22, 2.85, 3.38)], [(5.02, -1.02, 4.30), (6.95, -.62, 4.30), (7.75, 1.75, 3.62)]]
TAILED = [[(3.20, 1.35, 3.60), (3.22, 3.35, 3.30), (2.95, 5.75, 2.42)], [(3.88, .95, 3.88), (4.48, 2.35, 3.72), (4.72, 3.75, 3.14)], [(4.42, .30, 4.12), (5.50, 1.15, 4.06), (6.20, 2.25, 3.58)], [(4.70, -.55, 4.30), (6.05, .05, 4.36), (7.10, 1.05, 3.96)]]


@shape_of("wing", .8)
def wing_hook():
    """The long fingers sweep back like a sickle."""
    return dict(FINGERS=fingers(HOOK))


@shape_of("wing", .5)
def wing_streamers():
    """The inner finger is the longest, and draws the skin out to a tail behind."""
    return dict(FINGERS=fingers(TAILED), SCALLOP=[.34, .36, .15, .13])


@shape_of("wing", .6)
def wing_split():
    """A deep cut between the arm and the hand. Together with the deepest scallops it still ends well before the wrist, because
    the skin there would follow the tips of the fingers when they fold."""
    return dict(SCALLOP=[.16, .47, .13, .12])


@shape_of("wing", .8)
def wing_root():
    """The skin reaches down to the tail, or only to the ribs."""
    return dict(HIP=V(.15, 2.75, 1.66))


@shape_of("wing", .6)
def wing_billow():
    """Skin that is too large for its fingers and hangs between them."""
    return dict(SAG=[.14, .14, .13, .11])


def off_arm(P):
    """From the bones of the arm of a wing to each point, and how far along them that is, from 0 to 2."""
    J = [WING["root"], WING["elbow"], WING["wrist"]]; d, at, best = np.zeros_like(P), np.zeros(len(P)), np.full(len(P), 99.0)
    for k, (a, b) in enumerate(zip(J[:-1], J[1:])):
        t = np.clip((P - a) @ (b - a) / ((b - a) @ (b - a)), 0, 1); q = P - a - t[:, None] * (b - a); l = np.linalg.norm(q, axis=1); m = l < best; best[m], d[m], at[m] = l[m], q[m], k + t[m]
    return d, at


@shape_of("arm", .8)
def wing_arms(P):
    """Long arms, so the wrists are far from the body. The wing behind them stays as large."""
    k = .38; root, elbow, wrist = WING["root"], WING["elbow"], WING["wrist"]; far = np.array([0 * root, (elbow - root) * k, (wrist - root) * k]); return dict(ARM=dict(elbow=elbow + far[1], wrist=wrist + far[2])), np.stack([np.interp(off_arm(P)[1], [0, 1, 2], far[:, j]) for j in range(3)], 1)


@shape_of("arm", .6)
def wing_fingers(P):
    """Thick arms and fingers with knuckles that one sees from far."""
    d, at = off_arm(P); return dict(FR=[(a * 1.9, b * 1.8) for a, b in wings.FR]), d * (.60 * ss(.35, .9, at))[:, None]


def torn(row, col, cols, v):
    """Notches in the free edge, as old wings have. Rows move towards the arm, except on the fingers."""
    r = np.random.default_rng(5); cut = np.array([0 if q[1] != "u" else max(0, r.uniform(-.35, 1)) ** 1.3 for q in cols]); cut = cut * (np.arange(len(cols)) % 2 == 0) + .25 * cut
    return cut[col] * ss(.72, 1.0, v)


# ---- pieces: rows (x, y, z, radius) from root to tip. The game bends and stretches the rows and builds the mesh around them ---------
def skull(rows, sh=shape): return np.array([(*sh.head_pt(V(*q[:3])), q[3] * sh.HEAD_S) for q in rows])


def grown(P, sh):
    """The horns and spines that the model has. name -> (kind, place, rows, seg, rings, aspect, sunk, bone)."""
    out = {}
    for n, (rows, rings, seg, _, _) in P.HORNS.items(): out[n] = (n, 0, skull(rows, sh), seg, rings, 1.0, .045)
    for n, rows, jaw in P.small_spikes(): k = n.rstrip("0123456789"); out[n] = (k, int(n[len(k):]), skull(rows, sh), 7, 5, 1.0, 0)
    for n, rows, i in P.spine_rows(): out[n] = ("spine", i, np.array(rows), 8, 6, .34, 0)
    return out


def extra():
    """Pieces that no male has today. They hide under the skin until a trait lets them grow: (kind, place, rows, aspect, side, template)."""
    out = []
    M = np.array(parts.HORNS["horn_main"][0]); r0 = M[0, :3]; R = (M[:, :3] - r0) * .74 @ np.array([[1, 0, 0], [0, 1, .10], [0, -.10, 1]]) + np.outer(np.linspace(0, 1, 7), V(.13, 0, -.05)) + V(.150, .100, .160)
    out.append(("horn_second", 0, skull(np.c_[R, M[:, 3] * .70]), 1.0, V(1, 0, 0), "horn_main"))
    def spike(kind, at, p, out_, back, L, r, aspect=.8, side=None, lean=.55):
        d, b = unit(out_), unit(back); q = [(p - d * L * .25, r * 1.05), (p + d * L * .06, r), (p + d * L * .48 + b * L * lean * .35, r * .62), (p + d * L * .82 + b * L * lean * .9, r * .28), (p + d * L * .95 + b * L * lean * 1.35, .0007)]
        out.append((kind, at, np.array([(*a, c) for a, c in q]), aspect, V(1, 0, 0) if side is None else side, "spine"))
    def on(i, ang):
        p = on_trunk(i, ang, .97); c, n, _, t = trunk(i); o = unit((p - c) * V(1, 1, 1)); o = unit(o - t * (o @ t)); return p, o, t, np.cross(t, o)
    for ang, off, k in ((54, 0, 1.0), (24, .33, .8)):
        for j in range(8): i = .9 + off + j * .68; p, o, t, sd = on(i, ang); spike("mane", i, p, o, t, .32 * k * (1 - .35 * j / 7), .048, .75, sd, .62)
    for j in range(3): i = 6.7 + j * .62; p, o, t, sd = on(i, 50); spike("shoulder", j, p, o + V(0, 0, .5), t, (.38, .46, .36)[j], .078, .85, sd, .6)
    for ang, off in ((60, 0), (32, .38)):
        for j in range(13): i = 7.0 + off + j * .74; p, o, t, sd = on(i, ang); w = np.interp(i, [6, 9, 13, 17], [.085, .100, .085, .045]); low = 1 - (.62 if ang < 45 else .25) * ss(6.8, 7.8, i) * ss(13.4, 12.6, i); spike("scute", i, p, o, t, w * 1.75 * low, w * low ** .5, .62, sd, .5)      # closed wings lie on those of the flank
    for j, (n, a, d, L) in enumerate((("elbow", ARM["elbow"] + V(.03, .10, .03), V(.25, 1, .25), .16), ("elbow", ARM["elbow"] + V(.05, .07, -.16), V(.3, 1, .1), .11), ("hock", LEG["hock"] + V(.02, .06, .05), V(.15, 1, .35), .17), ("hock", LEG["hock"] + V(.02, .055, -.14), V(.2, 1, .1), .11))):
        spike("joint", j, a, d, V(0, .3, 1), L, L * .26, .8)
    for j, i in enumerate((18.3, 18.95, 19.55)): p, o, t, sd = on(i, 22); spike("thorn", j, p, o + t * .35, t, (.30, .34, .28)[j], .044, .85, sd, .7)
    c, n, rr, t = trunk(19.92); s = V(1, 0, 0)                 # two flat blades that point back make an arrowhead
    q = np.array([(*(c - t * .06), .075), (*(c + s * .06 + t * .00), .080), (*(c + s * .15 - t * .03), .058), (*(c + s * .235 - t * .10), .028), (*(c + s * .275 - t * .165), .0007)]); out.append(("barb", 0, q, .22, n, "spine"))
    for j in range(10): i = .85 + j * .58; p, o, t, sd = on(i, 12); spike("neckspike", i, p, o + V(0, 0, .12), t, .20 + .14 * np.sin(np.pi * (j + .6) / 10) ** .8, .040, .75, sd, .75)
    for j in range(10): i = 13.0 + j * .62; p, o, t, sd = on(i, 4); spike("tailspike", i, p, o, t, np.interp(j, [0, 3, 9], [.24, .31, .13]), np.interp(j, [0, 3, 9], [.050, .050, .022]), .6, sd, .6)
    p, o, t, sd = on(19.3, 90); q = [(p - o * .05, .052), (p + o * .05, .050), (p + o * .30 + t * .22, .046), (p + o * .58 + t * .18, .030), (p + o * .80 - t * .06, .0007)]; out.append(("sickle", 0, np.array([(*a, c) for a, c in q]), .36, V(1, 0, 0), "horn_cheek"))
    el, wr = WING["elbow"], WING["wrist"]; w = unit(wr - el); n = unit(np.cross(w, V(0, 0, 1))); n = n if n[1] < 0 else -n      # out of the front edge of the arm
    spike("wingspike", 0, el + V(0, .02, .03), V(-.15, .9, .75), V(.2, .6, .2), .34, .050, .8, None, .5)
    for j, (u, L) in enumerate(((.22, .17), (.42, .22), (.62, .25), (.82, .22))): spike("wingspike", 1 + j, el + (wr - el) * u + n * .055 + V(0, 0, .02), n + V(0, 0, .35), w, L, .032, .75, None, .7)
    f, back, up = unit(head_pt(V(0, 1, 0)) - head_pt(V(0, 0, 0))), V(0, -1, 0), V(0, 0, 1)
    for j, ang in enumerate((78, 51, 24, -3, -30)):                                                             # stout spikes of bone around the back of the head
        a = np.radians(ang); o = V(np.cos(a), 0, np.sin(a)); c = V(0, -.010, .065); rx = .150 + .030 * np.sin(a); k = (.27, .32, .31, .25, .17)[j]; q = c + o * rx
        rows = [(*(q - o * .05 + back * -.01), .054), (*(q + o * .02 + back * .03), .052), (*(q + o * k * .34 + back * k * .46), .041), (*(q + o * k * .60 + back * k * .88), .024), (*(q + o * k * .74 + back * k * 1.22), .0006)]
        out.append(("collar", j, skull(rows), .62, unit(f * .8 + V(o[0] * .55, 0, o[2] * .55)), "horn_cheek"))
    for j, (jw, rows) in enumerate(((0, [(.080, .872, .000, .016), (.105, .868, -.004, .015), (.205, .800, -.060, .012), (.290, .560, -.190, .0095), (.300, .260, -.290, .0070), (.265, -.010, -.300, .0042), (.245, -.190, -.235, .0008)]), (1, [(.040, .800, -.110, .012), (.046, .792, -.145, .011), (.080, .730, -.240, .0085), (.105, .590, -.340, .0060), (.105, .430, -.390, .0035), (.095, .330, -.380, .0007)]))):
        q = skull([(*(jaw_open(V(*q[:3])) if jw else q[:3]), q[3]) for q in rows]); out.append(("whisker", j, q, 1.0, V(1, 0, 0), "horn_cheek"))
    return out


# ---- the finished meshes -------------------------------------------------------------------------------------------------------------
def load(path):
    b = open(path, "rb").read(); n = struct.unpack("<I", b[12:16])[0]; j = json.loads(b[20:20 + n]); d = b[28 + n:]; T = {5121: np.uint8, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}; W = dict(SCALAR=1, VEC2=2, VEC3=3, VEC4=4)
    def acc(i): a = j["accessors"][i]; v = j["bufferViews"][a["bufferView"]]; w = W[a["type"]]; return np.frombuffer(d, T[a["componentType"]], a["count"] * w, v.get("byteOffset", 0) + a.get("byteOffset", 0)).reshape(a["count"], w)
    out = []
    for m in j["meshes"]:
        for p in m["primitives"]: A = p["attributes"]; out.append((m["name"], [acc(A[k]) for k in ("POSITION", "TEXCOORD_0", "JOINTS_0", "WEIGHTS_0")], acc(p["indices"]).ravel().astype(int)))
    return [j["nodes"][k]["name"] for k in j["skins"][0]["joints"]], out


def nearest(q, p, k=1, block=512):
    """The numbers of the k points of p that are nearest to each of q."""
    out = []
    for i in range(0, len(q), block): D = ((q[i:i + block, None] - p[None]) ** 2).sum(2); out.append(np.argpartition(D, k - 1, 1)[:, :k] if k > 1 else D.argmin(1)[:, None])
    return np.vstack(out)


def main():
    a = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []; art = a[0] if a else os.path.dirname(os.path.dirname(os.path.abspath(__file__))); t0 = time.time(); log = lambda *x: print(f"[{time.time() - t0:5.1f}s]", *x, flush=True)
    names, prims = load(os.path.join(art, "Dragon.glb")); ix = {n: i for i, n in enumerate(names)}; mesh = np.concatenate([[m] * len(d[0]) for m, d, _ in prims]); base = np.cumsum([0] + [len(d[0]) for _, d, _ in prims])
    pos, uv, jo, we = (np.concatenate([d[k] for _, d, _ in prims]) for k in range(4)); P = np.stack([pos[:, 0], -pos[:, 2], pos[:, 1]], 1).astype(float); N = len(P); we = we / we.sum(1, keepdims=True)
    of = lambda test: (we * np.array([test(n) for n in names])[jo]).sum(1)                                  # how much of a corner follows some bones
    group = {"head": lambda n: n.startswith(("head", "jaw", "tongue", "eye")), "fore": lambda n: n.startswith(("upperarm", "forearm", "hand", "f_")), "hind": lambda n: n.startswith(("thigh", "shin", "foot", "h_")), "wing": lambda n: n.startswith("wing")}
    share = {g: of(t) for g, t in group.items()}; share["trunk"] = 1 - sum(share.values()); T = rig.bone_table(); J = np.array([T[n][0] for n in names], float); mine = [next((g for g, t in group.items() if t(n)), "trunk") for n in names]
    roots = {"head": trunk(0)[0], "fore": ARM["shoulder"], "hind": LEG["hip"], "wing": WING["root"]}; flip = lambda Q: np.where(Q[:, :1] < 0, -1.0, 1.0) * V(1, 0, 0) + V(0, 1, 1); is_wing = mesh == "Dragon_Wings"
    # which hard part each corner is on
    hard = np.flatnonzero(mesh == "Dragon_Hard"); H = [(n, p["v"]) for n, p, _, _ in parts.all_parts()]
    for n, rows, i in wings.tip_claws(): q = parts.loft(rows, 6, 4); H += [(n + ".L", q["v"]), (n + ".R", q["v"] * parts.MX)]
    hv, hid = np.vstack([v for _, v in H]), np.repeat(np.arange(len(H)), [len(v) for _, v in H]); hit = nearest(P[hard], hv)[:, 0]; which = np.full(N, -1); which[hard] = hid[hit]; local = np.zeros(N, int); local[hard] = hit - np.r_[0, np.cumsum([len(v) for _, v in H])][hid[hit]]
    miss = np.linalg.norm(P[hard] - hv[hit], axis=1); log(f"{N} corners, {len(H)} hard parts, farthest corner {miss.max():.3f} m from its part"); assert miss.max() < .06
    part = lambda i: H[which[i]][0] if which[i] >= 0 else ""

    # ---- pieces: those of the model, then the new ones
    male, her = grown(parts, shape), None; F = forms.load("female"); her = grown(F.parts, F.shape); body = np.flatnonzero(mesh == "Dragon_Skin"); fem = load(os.path.join(art, "DragonFemale.glb"))[1]; fp = np.concatenate([d[0] for _, d, _ in fem]); fd = np.stack([fp[:, 0], -fp[:, 2], fp[:, 1]], 1) - P
    pieces, grain, new = [], [], dict(p=[], uv=[], jo=[], we=[], tri=[]); byname = {n: k for k, (n, _) in enumerate(H)}; tri = np.concatenate([t + b for (_, _, t), b in zip(prims, base)]).reshape(-1, 3); near_body = lambda q: int(body[((P[body] - q) ** 2).sum(1).argmin()])
    nth = lambda kind: sum(p["kind"] == kind for p in pieces); under = lambda kind, at: [float(x) for x in trunk(at)[2][:2]] if kind == "spine" else [0.0, 0.0]
    for n, (kind, at, rows, seg, rings, aspect, sunk) in male.items():
        for sd in ((".L", 1), (".R", -1)) if n + ".L" in byname else (("", 1),):
            m = np.flatnonzero(which == byname[n + sd[0]]); R = rows * [sd[1], 1, 1, 1]; grain += [(c, len(pieces), local[c] // seg, local[c] % seg) for c in m]
            pieces.append(dict(kind=kind, at=float(at), mirror=sd[1] < 0, seg=seg, rings=rings, aspect=aspect, sunk=sunk, side=[1, 0, 0], male=rows, female=her[n][2], root=near_body(R[1, :3]), new=False, nth=nth(kind), under=under(kind, at)))
    for kind, at, rows, aspect, side, template in extra():
        for sd in (1, -1):
            src = "spine30" if template == "spine" else template + (".L" if sd > 0 else ".R"); t = male[template if template != "spine" else "spine30"]; m = np.flatnonzero(which == byname[src]); re = np.full(N, -1); re[m] = np.arange(len(m)) + N + len(new["p"]); own = tri[(re[tri] >= 0).all(1)]
            R = rows * [sd, 1, 1, 1]; nb = near_body(R[1, :3]); grain += [(re[c], len(pieces), local[c] // t[3], local[c] % t[3]) for c in m]; f = re[own]; new["tri"] += list(f if sd > 0 or template != "spine" else f[:, ::-1])
            if kind == "joint": b = ix[("forearm" if at < 2 else "foot") + (".L" if sd > 0 else ".R")]; jw = ([b, 0, 0, 0], [1, 0, 0, 0])
            elif kind in ("horn_second", "collar"): jw = ([ix["head"], 0, 0, 0], [1, 0, 0, 0])
            elif kind == "whisker": jw = ([ix["jaw" if at else "head"], 0, 0, 0], [1, 0, 0, 0])
            elif kind == "wingspike": jw = ([ix[("wing_forearm" if at else "wing_upper") + (".L" if sd > 0 else ".R")], 0, 0, 0], [1, 0, 0, 0])
            else: jw = (jo[nb], we[nb])
            new["p"] += [R[1, :3]] * len(m); new["uv"] += list(uv[m]); new["jo"] += [jw[0]] * len(m); new["we"] += [jw[1]] * len(m); fr = rows.copy(); fr[:, :3] += fd[nb] * [sd, 1, 1]
            pieces.append(dict(kind=kind, at=float(at), mirror=sd < 0, seg=t[3], rings=t[4], aspect=aspect, sunk=.03 if template != "spine" else 0, side=list(side), male=rows, female=fr, root=nb, new=True, nth=nth(kind), under=under(kind, at)))
    log(f"{len(pieces)} pieces, {sum(p['new'] for p in pieces)} of them new, with {len(new['p'])} corners and {len(new['tri'])} triangles")

    # ---- shapes
    AP, side = np.abs(P) * V(1, 0, 0) + P * V(0, 1, 1), np.where(P[:, 0] < 0, -1.0, 1.0); JP, js = np.abs(J) * V(1, 0, 0) + J * V(0, 1, 1), np.where(J[:, 0] < -1e-6, -1.0, 1.0); wv = wings.build(); wi = nearest(AP[is_wing], wv["v"])[:, 0]; old_v, old_T, old_tips = winged(); records, blob = [], []
    def rows_of(Q): i, ang, _ = regions.trunk_coords(Q); return i, ang, np.array([np.interp(i * shape._TN, np.arange(len(shape._TS)), k) for k in (np.zeros(len(shape._TS)), shape._TS[:, 0], shape._TS[:, 1])]).T
    RP, RJ = rows_of(AP), rows_of(JP); lower = of(lambda n: n.startswith(("jaw", "tongue"))); lower = np.where(lower > .5, 1.0, 0.0); hd = share["head"] + 0
    hd = np.maximum(hd, ss(.16, -.12, head_inv(AP)[:, 1]) * 0 + of(lambda n: n == "neck_06") * ss(-.15, .05, head_inv(AP)[:, 1])); M, _, S = shape.head_matrix()
    def headed(f, Q, jw, rigid=True):
        h = head_inv(Q); c = np.where(jw[:, None] > 0, jaw_open(h, -shape.JAW_OPEN), h); d = f(c, jw)
        if rigid: r = np.linalg.norm(h - EYE, axis=1) / EYE_R; w = ss(2.6, 1.25, r)[:, None] * (1 - jw[:, None]); d = d * (1 - w) + f(EYE[None], np.zeros(1)) * w     # an eyeball stays round
        return (np.where(jw[:, None] > 0, jaw_open(c + d), h + d) - h) @ M.T
    for name, young, what, f in SHAPES:
        D, DJ = np.zeros((N, 3)), np.zeros((len(names), 3))
        if what == "trunk":
            D = f(AP, *RP) * share["trunk"][:, None]; DJ = np.zeros_like(JP)
            for ang in (-90, -45, 0, 45, 90):                   # a joint inside goes where the skin around it goes, and not with a bump on one side
                q = np.array([on_trunk(i, ang) for i in RJ[0]]); DJ += f(q, RJ[0], np.full(len(q), float(ang)), RJ[2]) * V(0, 1, 1) / 5
            DJ *= np.array([m == "trunk" for m in mine])[:, None]
            for g, r in roots.items(): d = f(r[None], *rows_of(r[None]))[0] * (V(1, 0, 0) if g in ("fore", "hind") else V(1, 1, 1)); D += np.outer(share[g], d); DJ += np.outer([m == g for m in mine], d)
        elif what == "limbs":
            for g in ("fore", "hind"): D += f(AP, g == "fore") * share[g][:, None]; DJ += f(JP, g == "fore") * np.array([m == g for m in mine])[:, None]
        elif what in ("head", "eye"): D = headed(f, AP, lower, what == "head") * hd[:, None]; DJ = headed(f, JP, np.array([float(n.startswith(("jaw", "tongue"))) for n in names]), what == "head") * np.array([m == "head" for m in mine])[:, None]
        else:
            if what == "arm": kw, d = f(AP); D = d * share["wing"][:, None]
            else: kw = f()
            v, t, tips = winged(**kw); D[is_wing] = (v - old_v)[wi]; DJ = np.array([(t[n][0] - old_T[n][0]) * [s, 1, 1] for n, s in zip(names, js)])
            for i in range(4):
                for sd in ".L", ".R": D[which == byname[f"wingtip{i}{sd}"]] = (tips[i] - old_tips[i])[1]
        DJ[ix["root"]] = 0; records.append((name, young, D * np.c_[side, np.ones(N), np.ones(N)], DJ * np.c_[js, np.ones(len(js)), np.ones(len(js))]))
    info = wv["info"]; cut = torn(info["row"], info["col"], info["cols"], info["v"]); C = info["C"]; D = np.zeros((N, 3)); step = (C[np.maximum(info["row"] - 7, 0), info["col"]] - C[info["row"], info["col"]]); D[is_wing] = (step * cut[:, None])[wi]; records.append(("wing_tears", .2, D * np.c_[side, np.ones(N), np.ones(N)], np.zeros((len(names), 3))))
    for name, test, k in (("claws", lambda n: "toe" in n or "dew" in n, .75), ("wing_claws", lambda n: n.startswith("thumb"), 1.1), ("fangs", lambda n: n.startswith("tooth"), 1.0)):
        D = np.zeros((N, 3))                                    # along the piece, away from its root
        for k_, (n, v) in enumerate(H):
            if not test(n): continue
            m = which == k_; r = v[:8 if name != "fangs" else 6].mean(0); d = P[m] - r; tip = v[-1] - r; t = np.clip(d @ tip / (tip @ tip), 0, 1); long = 1.0
            if name == "fangs": h = head_inv(np.abs(r) * V(1, 0, 0) + r * V(0, 1, 1)); jw = n.startswith("tooth_l"); y = jaw_open(h, -shape.JAW_OPEN)[1] if jw else h[1]; long = .35 + 1.7 * (bump(y - .885, .030) if jw else bump(y - .850, .034))
            D[m] = np.outer(t ** 1.3, tip) * k * long
        records.append((name, .3, D, np.zeros((len(names), 3))))
    log(f"{len(records)} shapes")

    # ---- write: a description as JSON, then arrays in the order of its list
    out = dict(corners=N, joints=names, pieces=[], shapes=[], arrays=[]); data = []
    def put(name, a): out["arrays"].append([name, a.dtype.str, list(a.shape)]); data.append(a.tobytes())
    for p in pieces: G = lambda r: np.c_[GAME(r[:, :3]), r[:, 3]].round(5).tolist(); out["pieces"].append(dict(p, male=G(p["male"]), female=G(p["female"]), side=GAME(V(*p["side"])).tolist()))
    g = np.array(grain); order = np.argsort(g[:, 0]); g = g[order]; put("grain", g.astype(np.uint32))
    put("new_position", GAME(np.array(new["p"])).astype(np.float32)); put("new_uv", np.array(new["uv"], np.float32)); put("new_bones", np.array(new["jo"], np.uint8)); put("new_weights", np.array(new["we"], np.float32)); put("new_triangles", np.array(new["tri"], np.uint32))
    owned = np.zeros(N, bool); owned[g[g[:, 0] < N][:, 0]] = True
    seats = []                                                  # skin right around a horn goes where the horn goes, so no gap opens
    for p in pieces:
        if p["kind"] in ("horn_main", "horn_cheek", "horn_side") and not p["new"]:
            m = p["male"][0]; c = m[:3] * V(-1 if p["mirror"] else 1, 1, 1); seats.append((p["root"], ss(2.1, 1.25, np.linalg.norm(P - c, axis=1) / m[3]) * ~owned))
    log(f"{len(seats)} seats of horns, with {sum(int((w > 0).sum()) for _, w in seats)} corners")
    for name, young, D, DJ in records:
        D = D + sum(w[:, None] * (D[root] - D) for root, w in seats); anchor = np.array([D[p["root"]] for p in pieces]); D = np.where(owned[:, None], 0, D); m = np.flatnonzero(np.abs(D).max(1) > 2e-4); out["shapes"].append(dict(name=name, young=young, moves=len(m)))
        put("corners", m.astype(np.uint32)); put("moves", GAME(D[m]).astype(np.float32)); put("joints", GAME(DJ).astype(np.float32)); put("anchors", GAME(anchor).astype(np.float32)); log(f"  {name}: {len(m)} corners, up to {np.linalg.norm(D, axis=1).max():.3f} m, joints up to {np.linalg.norm(DJ, axis=1).max():.3f} m")
    head = json.dumps(out).encode(); path = os.path.join(art, "DragonLooks.bin")
    with open(path, "wb") as w: w.write(struct.pack("<I", len(head))); w.write(head); [w.write(d) for d in data]
    log(f"{path}: {os.path.getsize(path) / 1e6:.1f} MB")


if __name__ == "__main__":
    main()
