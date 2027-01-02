"""Writes the deliverables: .blend, one .glb for each form, and textures. export.py -- workdir texdir outdir"""
import os, shutil, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *  # noqa: F403
import bpy, stage, shape, assemble, rig, check
W, tex, out = argv[:3]; t0 = time.time(); log = lambda *a: print(f"[{time.time() - t0:5.1f}s]", *a, flush=True); TD = os.path.join(out, "textures"); os.makedirs(TD, exist_ok=True)
for f in sorted(os.listdir(tex)):
    if f.startswith("T_Goat"): shutil.copyfile(os.path.join(tex, f), os.path.join(TD, f))
sc = stage.reset(); d = dict(np.load(os.path.join(W, "model.npz"))); doe = shape.Goat("Doe", fine=False); names = [n for n in rig.bones(doe) if n != "root"]; skin = rig.weights(doe, d, names); herd, cut = [], {}


def select(*objs):
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs: o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]


for form in FORMS:
    ob, info = assemble.build(W, TD, form); arm = rig.bind(ob, info, shape.Goat(form, fine=False), skin, names); arm.name = arm.data.name = file(form) + "_Rig"; col = bpy.data.collections.new(file(form)); sc.collection.children.link(col); herd.append((form, arm, ob)); cut[form] = assemble.triangles(ob, info)
    for o in (arm, ob):
        for c in list(o.users_collection): c.objects.unlink(o)
        col.objects.link(o)
    for g, keys in (("Body", ("root", "pelvis", "spine", "neck", "tail")), ("Head", ("head", "jaw", "ear")), ("Legs", ("clavicle", "upperarm", "forearm", "hand", "thigh", "shin", "foot", "hoof"))):
        bc = arm.data.collections.new(g); [bc.assign(b) for b in arm.data.bones if b.name.startswith(keys)]
    log(form, sum(len(p.vertices) - 2 for p in ob.data.polygons), "triangles,", len(arm.data.bones), "bones")

# game files: at rest, with half-size textures inside, and the occlusion where glTF expects it
ao = bpy.data.node_groups.new("glTF Material Output", "ShaderNodeTree"); ao.interface.new_socket("Occlusion", in_out="INPUT", socket_type="NodeSocketFloat"); small, added = {}, []
for im in [i for i in bpy.data.images if i.name.startswith("T_Goat")]: q = im.copy(); q.name = im.name + "_half"; q.scale(im.size[0] // 2, im.size[1] // 2); q.pack(); small[im] = q
for form, arm, ob in herd:
    nt = ob.data.materials[0].node_tree
    for n in list(nt.nodes):
        if n.type == "TEX_IMAGE": n.image = small[n.image]
        if n.type == "SEPARATE_COLOR": g = nt.nodes.new("ShaderNodeGroup"); g.node_tree = ao; nt.links.new(n.outputs[0], g.inputs[0]); added.append((nt, g))
    whole, ob.data = ob.data, cut[form]; rig.Pose(arm); select(arm, ob); bpy.ops.export_scene.gltf(filepath=os.path.join(out, file(form) + ".glb"), export_format="GLB", use_selection=True, export_animations=False, export_yup=True, export_skins=True, export_influence_nb=4, export_all_influences=False); ob.data = whole; bpy.data.meshes.remove(cut[form])
back = {q: im for im, q in small.items()}
for nt, g in added: nt.nodes.remove(g)
for _, _, ob in herd:
    for n in ob.data.materials[0].node_tree.nodes:
        if n.type == "TEX_IMAGE": n.image = back[n.image]
for q in back: bpy.data.images.remove(q)
bpy.data.node_groups.remove(ao); log("glb files written")


G = check.herd(out, log)                                                     # stops here if the game could not blend the three

# poses: one frame each, for every form its own, because the joints lie elsewhere
for form, arm, ob in herd:
    arm.animation_data_create()
    for label, fn in rig.POSES.items():
        arm.animation_data.action = None; P = rig.Pose(arm); fn(P); want = {b.name: b.matrix.copy() for b in arm.pose.bones}; act = bpy.data.actions.new(f"{form}_{label}"); act.use_fake_user = True; arm.animation_data.action = act
        for b in arm.pose.bones: b.keyframe_insert("rotation_quaternion", frame=1); b.keyframe_insert("location", frame=1); b.matrix_basis.identity()
        sc.frame_set(1); err = max(abs(b.matrix[i][k] - want[b.name][i][k]) for b in arm.pose.bones for i in range(4) for k in range(4)); assert err < 1e-3, (form, label, err)
    arm.animation_data.action = bpy.data.actions[f"{form}_Rest"]
for (form, arm, ob), x in zip(herd, (0, 1.05, -.80)): arm.location = (x, 0, 0); arm.hide_set(False)
sc.frame_start = sc.frame_end = 1; sc.frame_set(1); log("poses stored")

# a lit, framed scene to open into
old = set(sc.objects); stage.studio((0, 0, .5), .3, .32); stage.mesh("Floor", [(-15, -15, 0), (15, -15, 0), (15, 15, 0), (-15, 15, 0)], np.array([[0, 1, 2, 3]]), mat=stage.clay("Floor", (.16, .16, .16), .85)); stage.camera((1.9, -4.3, 1.25), (.08, 0, .46), 50); st = bpy.data.collections.new("Studio"); sc.collection.children.link(st)
for o in [o for o in sc.objects if o not in old]:
    for c in list(o.users_collection): c.objects.unlink(o)
    st.objects.link(o)
for s in bpy.data.screens:
    for a in s.areas:
        for sp in a.spaces:
            if sp.type == "VIEW_3D": sp.shading.type = "MATERIAL"; sp.region_3d.view_perspective = "CAMERA"
select(herd[0][1]); sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = 1920, 1080, 100; sc.cycles.samples = 128; bpy.ops.outliner.orphans_purge(do_recursive=True)
p = os.path.join(out, "Goat.blend"); bpy.ops.wm.save_as_mainfile(filepath=p, compress=True); bpy.ops.file.make_paths_relative(); bpy.ops.wm.save_mainfile(compress=True)
if os.path.exists(p + "1"): os.remove(p + "1")                        # the backup of the save a moment ago
log("blend saved")
