"""Every pose in clay or in colour. posetest.py -- workdir texdir|none form pose,pose [view]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *  # noqa: F403
import stage, shape, assemble, rig, look, bpy
W, tex, form, names = argv[:4]; view = argv[4] if len(argv) > 4 else "side"; z = {"Ram": 1.03, "Lamb": .56}.get(form, 1); stage.reset(); d = dict(np.load(os.path.join(W, "model.npz"))); ewe = shape.Sheep("Ewe", lumps=False); bn = [n for n in rig.bones(ewe) if n != "root"]
ob, info = assemble.build(W, None if tex == "none" else tex, form); arm = rig.bind(ob, info, shape.Sheep(form, lumps=False), rig.weights(ewe, d, bn), bn); arm.hide_render = True; look.studio(z)
for n in names.split(","):
    P = rig.Pose(arm); rig.POSES[n](P); look.camera(view, z); bpy.context.scene.camera.data.lens *= .82; stage.render(os.path.join(W, f"pose_{form}_{n}_{view}.png"), 1100, 900, 32)
