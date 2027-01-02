"""Every pose in clay or in colour. posetest.py -- workdir texdir|none form pose,pose [view,view]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *  # noqa: F403
import stage, shape, assemble, rig, look, bpy
W, tex, form, names = argv[:4]; views = argv[4].split(",") if len(argv) > 4 else ["side"]; z = SIZE[form]; stage.reset(); d = dict(np.load(os.path.join(W, "model.npz"))); doe = shape.Goat("Doe", fine=False); bn = [n for n in rig.bones(doe) if n != "root"]
ob, info = assemble.build(W, None if tex == "none" else tex, form); arm = rig.bind(ob, info, shape.Goat(form, fine=False), rig.weights(doe, d, bn), bn); arm.hide_render = True; look.studio(z)
for n in names.split(","):
    P = rig.Pose(arm); rig.POSES[n](P); bpy.context.view_layer.update(); print(form, n, "muzzle at", round(float((arm.matrix_world @ arm.pose.bones["head"].tail).z), 3))
    for view in views: look.camera(view, z); bpy.context.scene.camera.data.lens *= .82; stage.render(os.path.join(W, f"pose_{form}_{n}_{view}.png"), 1100, 900, 32)
