"""Quick looks. look.py -- outdir form view,view [workdir texdir]      without textures it shows the bare sculpt in clay"""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import argv, V, np
import bpy, stage, shape, parts
VIEW = {"side": ((3.4, .04, .62), (0, .04, .50), 62), "hero": ((1.9, -2.5, 1.05), (0, -.02, .50), 60), "front": ((.0, -3.5, .75), (0, 0, .50), 62), "head": ((.75, -1.45, .95), (0, -.58, .82), 62), "headside": ((1.6, -.58, .86), (0, -.58, .82), 75),
        "back": ((-1.9, 2.6, 1.15), (0, .02, .48), 60), "top": ((.01, .05, 4.2), (0, .05, 0), 60), "feet": ((.85, -1.15, .28), (.05, -.10, .12), 55)}


def camera(n, z):
    a, b, l = VIEW[n]; stage.camera(V(*a) * z, V(*b) * z, l)


def studio(z):
    stage.studio((0, 0, .5 * z), .256 * z, .32); stage.mesh("floor", [(-9, -9, 0), (9, -9, 0), (9, 9, 0), (-9, 9, 0)], np.array([[0, 1, 2, 3]]), mat=stage.clay("f", (.16, .16, .16), .85))


if __name__ == "__main__":
    out, form, views = argv[0], argv[1], argv[2].split(","); z = {"Ram": 1.03, "Lamb": .56}.get(form, 1.0); stage.reset()
    if len(argv) > 3: import assemble; assemble.build(argv[3], argv[4], form)
    else:
        sh = shape.Sheep(form); v, f = sh.S.mesh(*sh.bounds(), .003 * (sh.size if form == "Lamb" else 1)); stage.mesh("s", v, f, mat=stage.clay())
        for n, p in parts.build(sh).items():
            for s in (1, -1): stage.mesh(n, p["v"] * [s, 1, 1], p["f"][:, ::s], mat=stage.clay(n, (.30, .24, .20)))
    studio(z)
    for n in views: camera(n, z); stage.render(os.path.join(out, f"{'look' if len(argv) > 3 else 'clay'}_{form}_{n}.png"), 1300, 900, 48)
