"""Stage 3: ambient occlusion per texture set (left half baked, right half present as an occluder). ao.py -- workdir res"""
import sys, os, time
sys.path.insert(0, os.path.dirname(__file__))
import bpy
import numpy as np
import stage, assemble, bake
W, res = sys.argv[-2], int(sys.argv[-1]); t0 = time.time()
sc = stage.reset(); sc.cycles.use_denoising = False; sc.cycles.samples = 128
A = assemble.build(W, "none")
w = bpy.data.worlds.new("w"); sc.world = w; w.light_settings.distance = .45
d = np.load(os.path.join(W, "model.npz"))
jobs = {"body": (d["v"], d["body_f"], d["body_uv"]), "head": (np.vstack([d["v"], d["tongue_v"]]), np.vstack([d["head_f"], d["tongue_f"] + len(d["v"])]), np.vstack([d["head_uv"], d["tongue_uv"]])),
        "wing": (d["wing_v"], d["wing_f"], d["wing_uv"]), "hard": (d["hard_v"], d["hard_f"], d["hard_uv"])}
hide = {"body": ["skin"], "head": ["skin", "tongue"], "wing": ["wing"], "hard": ["hard"]}
MX = [-1, 1, 1]
for n, (v, F, uv) in jobs.items():
    m = bpy.data.materials.new(n); m.use_nodes = True; nd = m.node_tree.nodes.new("ShaderNodeTexImage")
    im = bpy.data.images.new(n, res, res, float_buffer=True, is_data=True); im.pixels.foreach_set(np.full(res * res * 4, 1, np.float32)); nd.image = im; m.node_tree.nodes.active = nd
    ob = assemble.obj("bake", v, F, uv, [m])
    bpy.ops.object.select_all(action="DESELECT"); ob.select_set(True); bpy.context.view_layer.objects.active = ob
    # take the original of this part out, keep its mirror twin and everything else as occluders
    for k in hide[n]: A[k].hide_render = True
    bare = None
    if n in ("body", "head"):                                   # no two dragons have the same horns and spines, so they must not leave their shade on the skin. Where a short horn stood in the place of a long one, it looked like a hole
        A["hard"].hide_render = True; bare = stage.mesh("bare", d["hard_v"], d["hard_f"][np.isin(d["hard_mat"][d["hard_id"]], ("tooth", "claw"))])
    f2 = F[:, ::-1]; tw = stage.mesh("twin", v * MX, f2) if n != "hard" else None
    rest = None
    if n in ("body", "head"):
        o = d["head_f"] if n == "body" else d["body_f"]; rest = stage.mesh("rest", np.vstack([d["v"], d["v"] * MX]), np.vstack([o, o[:, ::-1] + len(d["v"])]))
    bpy.ops.object.bake(type="AO", margin=16, use_clear=False)
    a = np.empty(res * res * 4, np.float32); im.pixels.foreach_get(a); a = a.reshape(res, res, 4)[..., 0]
    # The roots of wings, horns and spines lie inside the body, where no light comes. A flat fold or a horn that lies low shows some of that, and then it looked like a hole
    if n == "wing": a = np.maximum(a, .7)
    if n == "hard":
        grown = np.isin(d["hard_mat"][d["hard_id"]], ("horn", "spine")); M = bake.Map(F, uv, res); a = np.maximum(a, .5 * M.finish(grown[M.face[M.tri]], 16)[..., 0])
    np.save(os.path.join(W, f"ao_{n}.npy"), a); print(n, "ao mean", a.mean().round(3), round(time.time() - t0, 1), "s")
    for k in {*hide[n], "hard"}: A[k].hide_render = False
    for x in (ob, tw, rest, bare):
        if x: bpy.data.objects.remove(x)
