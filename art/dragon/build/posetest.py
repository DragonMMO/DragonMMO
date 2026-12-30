"""Deformation check: posetest.py -- workdir texdir pose view,view"""
import sys, os
sys.path.insert(0, os.path.dirname(__file__))
import numpy as np, bpy, time
import stage, assemble, rig, shape, poses
a = sys.argv[sys.argv.index("--") + 1:]; W, tex, pose, views = a[0], a[1], a[2], a[3].split(",")
t = time.time(); stage.reset(); A = assemble.build(W, tex); S = shape.build(); rig.bind(S, A); print("bound", round(time.time() - t, 1), "s, bones", len(A["bones"]))
getattr(poses, pose)(rig.Pose(A["arm"])); A["arm"].hide_render = True
stage.studio((0, 0, 2.2), 1.25, .32)
if pose != "glide": stage.mesh("floor", [(-60, -60, 0), (60, -60, 0), (60, 60, 0), (-60, 60, 0)], np.array([[0, 1, 2, 3]]), mat=stage.clay("f", (.16, .16, .16), .85))
VIEW = {"side": ((15, .6, 2.6), (0, .6, 1.9), 40), "hero": ((8.2, -10.6, 2.7), (.5, .2, 2.2), 38), "back": ((-7.5, 8.5, 5.0), (0, .6, 2.0), 36), "top": ((0, -1, 20), (0, .5, 0), 38), "front": ((1.5, -15, 3.2), (0, .3, 2.4), 36), "under": ((5.5, -9.5, -2.6), (.4, .2, 2.0), 34), "wrist": (None, None, 50), "wrist2": (None, None, 50), "wrist3": (None, None, 50), "paw": ((3.4, -3.6, 1.2), (.7, -.6, .9), 45), "head": ((2.9, -6.0, 3.9), (.1, -3.5, 3.5), 48)}
for n in views:
    p, q, l = VIEW[n]
    if p is None: h = A["arm"].pose.bones["wing_hand.R"].head; q = tuple(h); o = {"wrist": (-1.6, -1.4, .5), "wrist2": (-1.2, 1.6, .9), "wrist3": (1.3, -1.7, -.2)}[n]; p = (h.x + o[0], h.y + o[1], h.z + o[2])
    stage.camera(p, q, l); stage.render(os.path.join(W, f"pose_{pose}_{n}.png"), 1500, 950, 32)
