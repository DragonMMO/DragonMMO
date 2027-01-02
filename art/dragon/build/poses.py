"""Reference poses. Each one starts from the bind pose."""
import numpy as np
from mathutils import Matrix, Vector


def fold_wings(P, open_=0.0, sides="LR"):
    """0 = folded along the flanks, 1 = the spread bind pose."""
    B = P.arm.pose.bones; data = P.arm.data.bones
    def go(n, s, d, nrm):
        rest = data[n].matrix_local.to_3x3(); y0, z0 = rest.col[1], rest.col[2]
        d, nrm = Vector((d[0] * s, d[1], d[2])).normalized(), Vector((nrm[0] * s, nrm[1], nrm[2])).normalized()
        y = d.lerp(y0, open_).normalized(); z = nrm.lerp(z0, open_)
        P.aim(n, y, z)
    for sd in sides:
        s = 1 if sd == "L" else -1
        go(f"wing_upper.{sd}", s, (.42, .86, .30), (.80, -.25, .55))
        go(f"wing_forearm.{sd}", s, (.10, -.97, .20), (.92, .10, .35))
        go(f"wing_web_01.{sd}", s, (-.02, .93, -.30), (.95, .02, .20)); go(f"wing_web_02.{sd}", s, (-.10, .95, -.28), (.95, .06, .20))
        for i in range(4):
            k = 3 - i                                           # leading finger on top, the others fan slightly below it
            for j, (dz, dx) in enumerate(((-.05, .03), (-.13, -.02), (-.22, -.07))):
                go(f"wing_f{i + 1}_{j + 1:02d}.{sd}", s, (dx + .012 * k, 1, dz - .085 * k), (.96, .04, .26))


def rest(P): pass


def folded(P):
    fold_wings(P)


def jawtest(P):
    P.turn("jaw", (1, 0, 0), -13)
    for n, d in (("neck_02", 8), ("neck_03", 10), ("neck_04", 10), ("neck_05", 6)): P.turn(n, (0, 0, 1), d)
    P.turn("head", (0, 0, 1), 12)


def _bend(P, names, axis, degs):
    for n, d in zip(names, degs): P.turn(n, axis, d)


NECK = [f"neck_{i:02d}" for i in range(1, 7)]
TAIL = [f"tail_{i:02d}" for i in range(1, 11)]
X, Z = (1, 0, 0), (0, 0, 1)


def _feet(P, off, flat=False):
    """Shift each planted foot by off[bone] while the body stays where it is. flat: undo whatever tilt the body gave the feet."""
    B = P.arm.pose.bones; data = P.arm.data.bones
    for k, o in off.items():
        side = k[-1]; front = k.startswith("hand")
        t = data[k].head_local + Vector(o)
        P.leg(("upperarm." if front else "thigh.") + side, ("forearm." if front else "shin.") + side, k, t, (0, 1, 0) if front else (0, -1, .15))
        if flat: b = B[k]; b.matrix = Matrix.Translation(b.head.copy()) @ data[k].matrix_local.to_3x3().to_4x4(); P.up()


def perch(P):
    """Alert on a ledge: neck arched, head turned, mouth open, wings half raised."""
    P.move("pelvis", (0, .06, -.07))
    P.turn("pelvis", X, -3)
    _bend(P, NECK, X, (-9, -10, -8, 2, 12, 14)); _bend(P, NECK, Z, (2, 2, 1, 0, -2, -3))
    P.turn("head", X, 5); P.turn("head", Z, -5); P.turn("jaw", X, 9)
    _bend(P, TAIL, Z, (-6, -8, -9, -9, -7, -2, 5, 11, 15, 17)); _bend(P, TAIL, X, (2, 2, 1, 0, -1, -3, -5, -6, -6, -5))
    fold_wings(P, .80, "L"); fold_wings(P, .58, "R")
    for sd, s in (("L", 1), ("R", -1)):
        P.turn(f"wing_upper.{sd}", (0, 1, 0), -20 * s); P.turn(f"wing_forearm.{sd}", (0, 1, 0), -6 * s)
        for i in range(4): P.turn(f"wing_f{i + 1}_02.{sd}", (0, 1, 0), 5 * s); P.turn(f"wing_f{i + 1}_03.{sd}", (0, 1, 0), 8 * s)
    _feet(P, {"hand.L": (.05, -.38, 0), "hand.R": (-.03, .16, 0), "foot.L": (.05, .28, 0), "foot.R": (-.05, -.26, 0)})


def calm(P):
    """Standing at ease with the wings folded and the mouth shut."""
    _bend(P, NECK, X, (-5, -6, -4, 2, 8, 8)); _bend(P, NECK, Z, (-3, -4, -5, -5, -4, -3))
    P.turn("head", X, 2); P.turn("jaw", X, -12.5)
    _bend(P, TAIL, Z, (-3, -5, -7, -7, -6, -3, 3, 8, 12, 14)); _bend(P, TAIL, X, (3, 3, 2, 1, 0, -2, -4, -6, -7, -7))
    fold_wings(P)
    _feet(P, {"hand.L": (0, .14, 0), "hand.R": (0, -.26, 0), "foot.L": (0, -.22, 0), "foot.R": (0, .22, 0)})


def glide(P):
    """In flight: wings spread, neck stretched forward, legs tucked back."""
    P.turn("pelvis", X, 4)
    _bend(P, NECK, X, (10, 9, 6, 2, -4, -8)); P.turn("head", X, -10); P.turn("jaw", X, -11)
    _bend(P, TAIL, X, (-5, -4, -3, -2, 1, 2, 2, 2, 1, 1)); _bend(P, TAIL, Z, (1, 2, 3, 3, 2, 0, -3, -5, -6, -6))
    B = P.arm.pose.bones
    for sd, s in (("L", 1), ("R", -1)):
        P.swing(f"upperarm.{sd}", (.16 * s, .75, -.64)); P.swing(f"forearm.{sd}", (0, -.97, -.24)); P.swing(f"hand.{sd}", (0, .80, -.60))
        P.swing(f"thigh.{sd}", (.14 * s, .42, -.90)); P.swing(f"shin.{sd}", (.02 * s, .99, .05)); P.swing(f"foot.{sd}", (0, .97, -.24))
        for n in B.keys():
            if n.endswith(f".{sd}") and "toe" in n: P.turn(n, X, 26 if n.startswith("f") else 14)
        P.turn(f"wing_upper.{sd}", (0, 1, 0), 9 * s); P.turn(f"wing_forearm.{sd}", (0, 1, 0), 7 * s)
        for i in range(4): P.turn(f"wing_f{i + 1}_02.{sd}", (0, 1, 0), -4 * s); P.turn(f"wing_f{i + 1}_03.{sd}", (0, 1, 0), -7 * s)


def sit(P):
    """Sitting like a pup: rump down, head tilted, wings loosely folded."""
    P.move("pelvis", (0, -.15, -1.24)); P.turn("pelvis", X, -40)
    _bend(P, ["spine_01", "spine_02", "spine_03"], X, (0, 4, 8))
    _bend(P, NECK, X, (4, 6, 7, 7, 6, 5)); P.turn("head", X, 4); P.turn("head", (0, 1, 0), 10); P.turn("head", Z, 8); P.turn("jaw", X, -9)
    _bend(P, TAIL, X, (30, 10, 3, 0, -2, -2, -1, 0, 0, 0)); _bend(P, TAIL, Z, (4, 8, 12, 15, 17, 17, 15, 13, 12, 12))
    fold_wings(P, .04)
    for sd in "LR":
        for n in ("wing_upper", "wing_forearm"): P.turn(f"{n}.{sd}", X, -14)
    _feet(P, {"hand.L": (-.05, .42, 0), "hand.R": (.05, .52, 0), "foot.L": (.26, -.72, 0), "foot.R": (-.26, -.66, 0)}, True)


def play(P):
    """Play bow: chest low, rump high, wings flicked up, mouth open."""
    P.move("pelvis", (0, .10, -.06)); P.turn("pelvis", X, 13)
    _bend(P, ["spine_01", "spine_02", "spine_03"], X, (2, 1, 0))
    _bend(P, NECK, X, (-6, -8, -8, -4, 0, 4)); P.turn("head", X, -4); P.turn("head", (0, 1, 0), -12); P.turn("head", Z, 10); P.turn("jaw", X, 7)
    _bend(P, TAIL, X, (-8, 0, 4, 6, 6, 4, 2, 0, -3, -5)); _bend(P, TAIL, Z, (6, 8, 9, 9, 8, 6, 2, -4, -9, -12))
    fold_wings(P, .62, "L"); fold_wings(P, .55, "R")
    for sd, s in (("L", 1), ("R", -1)): P.turn(f"wing_upper.{sd}", (0, 1, 0), -24 * s)
    _feet(P, {"hand.L": (.12, -.60, 0), "hand.R": (-.12, -.45, 0), "foot.L": (.10, .18, 0), "foot.R": (-.08, .02, 0)}, True)


def tend(P):
    """A grown dragon lowering its head to a hatchling in front of it."""
    _bend(P, NECK, X, (14, 16, 16, 14, 8, 2)); P.turn("head", X, -34); P.turn("head", (0, 1, 0), 6); P.turn("jaw", X, -12.5)
    _bend(P, TAIL, Z, (-3, -5, -7, -7, -6, -3, 3, 8, 12, 14)); _bend(P, TAIL, X, (3, 3, 2, 1, 0, -2, -4, -6, -7, -7))
    fold_wings(P, .05)
    _feet(P, {"hand.L": (0, .20, 0), "hand.R": (0, -.26, 0), "foot.L": (0, -.22, 0), "foot.R": (0, .22, 0)})


def gaze(P):
    """The hatchling, sitting, looks up."""
    sit(P); P.turn("head", (0, 1, 0), -10); _bend(P, NECK[3:], X, (-5, -7, -8)); P.turn("head", X, -14); P.turn("jaw", X, 5)


def _whole(pose):
    def struck(P): pose(P); P.shoulders()
    return struck


for _name in ("rest", "folded", "jawtest", "perch", "calm", "glide", "sit", "play", "tend", "gaze"): globals()[_name] = _whole(globals()[_name])
