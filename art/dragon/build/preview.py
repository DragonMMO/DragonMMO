"""Fast clay preview of the sculpt. blender -b -P preview.py -- outdir view[,view] [voxel]"""
import sys, os, time
sys.path.insert(0, os.path.dirname(__file__))
import numpy as np
import stage, shape
argv = sys.argv[sys.argv.index("--") + 1:]
out, views = argv[0], argv[1].split(",")
h = float(argv[2]) if len(argv) > 2 else .012
sc = stage.reset()
t = time.time()
S = shape.build()
CAM = {
    "side": ((13, -.2, 1.9), (0, 1.0, 1.75), 42, 1600, 700), "front": ((0, -15, 2.6), (0, 0, 2.0), 50, 1000, 800),
    "three": ((6.5, -9.0, 3.2), (0, -.4, 1.75), 42, 1500, 950), "back": ((-7, 9, 5), (0, .5, 1.7), 42, 1400, 900),
    "body": ((5.2, -3.6, 2.2), (0, -.1, 1.45), 40, 1400, 950), "top": ((0, .9, 24), (0, .91, 0), 40, 1400, 1200),
    "head": ((2.35, -5.75, 3.62), (0, -3.72, 3.38), 60, 1500, 950), "headside": ((3.6, -3.72, 3.42), (0, -3.72, 3.36), 66, 1500, 900),
    "headfront": ((.45, -6.9, 3.35), (0, -3.72, 3.36), 72, 900, 900), "headtop": ((.6, -4.0, 6.6), (0, -3.72, 3.35), 66, 900, 900),
    "hero": ((9.5, -11.5, 3.0), (.6, .3, 2.5), 34, 1500, 950), "above": ((-9, -10, 11), (0, .6, 2.2), 36, 1500, 950), "under": ((7, 6, .8), (.8, .5, 2.8), 30, 1500, 950),
    "feet": ((2.6, -2.9, .75), (.3, -.9, .45), 45, 1300, 800), "mouth": ((.85, -5.35, 2.85), (.02, -4.05, 3.2), 60, 1200, 900)}
lo, hi = map(np.array, shape.bounds())
if any(v.startswith("head") or v == "mouth" for v in views):
    lo, hi, h = np.array((-.7, -4.8, 2.5)), np.array((.7, -2.5, 4.1)), min(h, .0045)
v, q = S.mesh(lo, hi, h)
v, n = S.project(v, 2)
ob = stage.mesh("body", v, q, mat=stage.clay())
print("MESH", len(v), len(q), round(time.time() - t, 1), "s")
if "parts" in argv:
    import parts
    parts.preview(S)
if "wings" in argv:
    import wings
    wings.preview()
c = (0, 0, 2) if h > .005 else (0, -3.8, 3.4)
stage.studio(c, 1.0 if h > .005 else .32)
if h > .005 and "nofloor" not in argv:
    stage.mesh("floor", [(-40, -40, 0), (40, -40, 0), (40, 40, 0), (-40, 40, 0)], np.array([[0, 1, 2, 3]]), mat=stage.clay("f", (.2, .2, .2), .9))
for name in views:
    a, b, lens, W, H = CAM[name]
    stage.camera(a, b, lens)
    stage.render(os.path.join(out, name + ".png"), W, H, 40)
print("DONE", round(time.time() - t, 1), "s")
