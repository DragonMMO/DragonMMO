"""Quick textured look in the rest pose. look.py -- workdir texdir outdir view,view [samples]"""
import sys, os
sys.path.insert(0, os.path.dirname(__file__))
import bpy, math
import numpy as np
import stage, assemble
a = sys.argv[sys.argv.index("--") + 1:]
W, tex, out, views = a[0], a[1], a[2], a[3].split(","); smp = int(a[4]) if len(a) > 4 else 64
sc = stage.reset(); A = assemble.build(W, tex)
VIEW = {"hero": ((8.2, -10.6, 2.7), (.8, .2, 2.45), 35, 1600, 1000), "head": ((2.35, -5.75, 3.62), (0, -3.72, 3.40), 58, 1600, 1000), "headside": ((3.4, -3.72, 3.5), (0, -3.72, 3.40), 62, 1600, 1000),
        "body": ((5.4, -3.2, 2.5), (0, .1, 1.6), 38, 1600, 1000), "back": ((-6.5, 7.5, 5.2), (0, .6, 2.0), 36, 1600, 1000), "eye": ((1.05, -4.25, 3.85), (.12, -3.72, 3.62), 70, 1400, 900),
        "belly": ((3.4, -5.0, .7), (0, -1.6, 2.0), 40, 1600, 1000), "foot": ((1.9, -2.7, .75), (.5, -1.2, .25), 50, 1400, 900), "wingtop": ((4.5, -7.5, 8.5), (3.6, .8, 3.4), 34, 1600, 1000),
        "wingglow": ((7.5, 6.5, 1.0), (2.8, .8, 3.2), 30, 1600, 1000), "scales": ((2.5, -1.9, 2.6), (.3, .5, 1.95), 60, 1600, 1000)}
stage.studio((0, 0, 2.2), 1.25, .32)
stage.mesh("floor", [(-60, -60, 0), (60, -60, 0), (60, 60, 0), (-60, 60, 0)], np.array([[0, 1, 2, 3]]), mat=stage.clay("f", (.16, .16, .16), .85))
for n in views:
    p, t, l, w, h = VIEW[n]
    stage.camera(p, t, l); stage.render(os.path.join(out, "look_" + n + ".png"), w, h, smp)
