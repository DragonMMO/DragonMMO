"""Shows the low-poly mesh and the charts. wire.py -- workdir form view,view"""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import argv, np, MX
import stage, look
W, form, views = argv[0], argv[1], argv[2].split(","); d = np.load(os.path.join(W, "model.npz")); z = {"Ram": 1.03, "Lamb": .56}.get(form, 1); stage.reset(); v, F = d[form], d["f"]
rng = np.random.default_rng(3); lab = np.r_[d["label"], 10 + d["part"][d["part"] > 0]]; ob = stage.mesh("half", v, F, smooth=False); C = rng.uniform(.12, .6, (20, 3)); [ob.data.materials.append(stage.clay(f"c{i}", tuple(c))) for i, c in enumerate(C)]; ob.data.polygons.foreach_set("material_index", lab.astype(np.int32))
o2 = stage.mesh("other", v * MX, F[:, ::-1], smooth=False, mat=stage.clay())
for o in (ob, o2): m = o.modifiers.new("w", "WIREFRAME"); m.thickness = .0012 * z; m.use_replace = False; m.material_offset = 30; o.data.materials.append(stage.clay("wire", (.01, .02, .05)))
stage.studio((0, 0, .5 * z), .256 * z, .4)
for n in views: look.camera(n, z); stage.render(os.path.join(W, f"wire_{form}_{n}.png"), 1300, 900, 32)
