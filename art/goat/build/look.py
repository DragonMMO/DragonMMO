"""Quick looks. look.py -- outdir form view,view [workdir texdir]      without textures it shows the bare sculpt in clay"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *  # noqa: F403
import bpy, stage, shape, parts
VIEW = {"side": ((4.2, -.10, .62), (0, -.10, .56), 72), "hero": ((1.9, -2.6, 1.05), (0, -.10, .56), 60), "front": ((.0, -3.6, .80), (0, 0, .56), 64), "head": ((.75, -1.45, 1.05), (0, -.58, .90), 66), "headside": ((1.6, -.60, .92), (0, -.60, .90), 75), "face": ((.0, -1.9, .98), (0, -.60, .90), 85),
        "back": ((-1.9, 2.6, 1.15), (0, .02, .52), 60), "top": ((.01, -.10, 4.2), (0, -.10, 0), 60), "feet": ((.85, -1.15, .28), (.05, -.08, .12), 55), "eye": ((.55, -.98, 1.02), (.03, -.58, .93), 105), "croup": ((1.1, 1.0, 1.25), (.02, .28, .72), 95), "tail": ((.7, 1.5, .95), (0, .42, .70), 110), "haunch": ((1.5, 1.1, .75), (0, .20, .48), 62)}


def camera(n, z): a, b, l = VIEW[n]; stage.camera(V(*a) * z, V(*b) * z, l)
def studio(z): stage.studio((0, 0, .5 * z), .256 * z, .32); stage.mesh("floor", [(-9, -9, 0), (9, -9, 0), (9, 9, 0), (-9, 9, 0)], np.array([[0, 1, 2, 3]]), mat=stage.clay("f", (.16, .16, .16), .85))


if __name__ == "__main__":
    out, form, views = argv[0], argv[1], argv[2].split(","); z = SIZE[form]; stage.reset()
    if len(argv) > 3: import assemble; assemble.build(argv[3], argv[4], form)
    else:
        sh = shape.Goat(form); lo, hi = sh.bounds(); near = all(n in ("head", "headside", "face", "eye") for n in views)
        if near: lo, hi = V(lo[0], lo[1], .70 * z), V(hi[0], -.36 * z, hi[2])
        v, f = sh.S.mesh(lo, hi, (.0011 if near else .003) * z); stage.mesh("s", v, f, mat=stage.clay())
        if not near: print(form, "long", np.ptp(v[:, 1]).round(3), "from", v.min(0).round(3), "to", v.max(0).round(3), "withers", v[np.abs(v[:, 1] + .17 * z) < .03 * z, 2].max().round(3))
        for n, p in parts.build(sh).items():
            for s in (1, -1): stage.mesh(n, p["v"] * [s, 1, 1], p["f"][:, ::s], mat=stage.clay(n, (.30, .24, .20)))
    studio(z)
    for n in views: camera(n, z); stage.render(os.path.join(out, f"{'look' if len(argv) > 3 else 'clay'}_{form}_{n}.png"), 1300, 900, 48)
