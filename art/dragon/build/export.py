"""Writes the deliverables: .blend, .fbx, .glb and textures. export.py -- workdir texdir outdir"""
import sys, os, shutil, time
sys.path.insert(0, os.path.dirname(__file__))
import bpy
import numpy as np
import stage, assemble, rig, shape, poses
W, tex, out = sys.argv[sys.argv.index("--") + 1:][:3]; t0 = time.time(); log = lambda *a: print(f"[{time.time() - t0:5.1f}s]", *a, flush=True)
POSES = (("Rest", "rest"), ("Alert", "perch"), ("Calm", "calm"), ("Glide", "glide"))
TD = os.path.join(out, "textures"); os.makedirs(TD, exist_ok=True)
for f in sorted(os.listdir(tex)):
    if f.startswith("T_Dragon_"): shutil.copyfile(os.path.join(tex, f), os.path.join(TD, f))
sc = stage.reset(); A = assemble.build(W, TD); rig.bind(shape.build(), A); arm = A["arm"]; obs = [A["skin"], A["tongue"], A["wing"], A["hard"], *A["eyes"]]
col = bpy.data.collections.new("Dragon"); sc.collection.children.link(col)
for o in (arm, *obs):
    for c in list(o.users_collection): c.objects.unlink(o)
    col.objects.link(o)
# vertices no face uses would only bloat the files
for o in obs:
    me = o.data; used = np.zeros(len(me.vertices), bool); vi = np.empty(len(me.loops), np.int32); me.loops.foreach_get("vertex_index", vi); used[vi] = True
    if not used.all():
        bpy.context.view_layer.objects.active = o; bpy.ops.object.select_all(action="DESELECT"); o.select_set(True); bpy.ops.object.mode_set(mode="EDIT"); bpy.ops.mesh.select_all(action="SELECT"); bpy.ops.mesh.delete_loose(use_verts=True, use_edges=True, use_faces=False); bpy.ops.object.mode_set(mode="OBJECT")
tris = {o.name: sum(len(p.vertices) - 2 for p in o.data.polygons) for o in obs}; log("triangles", tris, "total", sum(tris.values()), "| bones", len(arm.data.bones))
# bone groups, so parts of the rig can be hidden
for g, keys in (("Body", ("root", "pelvis", "spine", "neck", "tail")), ("Head", ("head", "jaw", "tongue", "eye")), ("Wings", ("wing",)), ("Legs", ("clavicle", "upperarm", "forearm", "hand", "thigh", "shin", "foot", "f_", "h_"))):
    bc = arm.data.collections.new(g)
    for b in arm.data.bones:
        if b.name.startswith(keys): bc.assign(b)
loose = [b.name for b in arm.data.bones if not b.collections]; assert not loose, loose


def select(objs):
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs: o.select_set(True)
    bpy.context.view_layer.objects.active = arm


# game files: bind pose, wing glow swapped for a plain surface that every engine understands
rig.Pose(arm); wm = A["mats"]["Wing"]; plain = assemble.material("Wing", TD); plain.name = "M_Dragon_Wing_plain"
wm.name = "M_Dragon_Wing_glow"; plain.name = "M_Dragon_Wing"; A["wing"].data.materials[0] = plain
select([arm, *obs]); arm.name = "Armature"
bpy.ops.export_scene.fbx(filepath=os.path.join(out, "Dragon.fbx"), use_selection=True, object_types={"ARMATURE", "MESH"}, add_leaf_bones=False, bake_anim=False, use_tspace=True, mesh_smooth_type="FACE", path_mode="RELATIVE", use_armature_deform_only=False)
arm.name = "Dragon_Rig"; log("fbx")
ao = bpy.data.node_groups.new("glTF Material Output", "ShaderNodeTree"); ao.interface.new_socket("Occlusion", in_out="INPUT", socket_type="NodeSocketFloat"); small = {}
for im in list(bpy.data.images):                                     # half-size copies keep the single-file version light
    if im.name.startswith("T_Dragon") and im.size[0] > 1024:
        q = im.copy(); q.name = im.name + "_half"; q.scale(im.size[0] // 2, im.size[1] // 2); q.pack(); small[im] = q
added = []
for m in {s.material for o in obs for s in o.material_slots}:
    nt = m.node_tree
    for n in list(nt.nodes):
        if n.type == "TEX_IMAGE" and n.image in small: n.image = small[n.image]
        if n.type == "SEPARATE_COLOR": g = nt.nodes.new("ShaderNodeGroup"); g.node_tree = ao; nt.links.new(n.outputs[0], g.inputs[0]); added.append((nt, g))
bpy.ops.export_scene.gltf(filepath=os.path.join(out, "Dragon.glb"), export_format="GLB", use_selection=True, export_animations=False, export_yup=True, export_skins=True, export_influence_nb=4, export_all_influences=False)
log("glb")
back = {q: im for im, q in small.items()}
for nt, g in added: nt.nodes.remove(g)
for m in bpy.data.materials:
    for n in (m.node_tree.nodes if m.node_tree else ()):
        if n.type == "TEX_IMAGE" and n.image in back: n.image = back[n.image]
A["wing"].data.materials[0] = wm; bpy.data.materials.remove(plain); wm.name = "M_Dragon_Wing"
for q in back: bpy.data.images.remove(q)
bpy.data.node_groups.remove(ao)
# poses, one frame each
arm.animation_data_create()
for label, fn in POSES:
    arm.animation_data.action = None                                 # or the last pose bleeds into this one
    P = rig.Pose(arm); getattr(poses, fn)(P); want = {b.name: b.matrix.copy() for b in arm.pose.bones}; act = bpy.data.actions.new("Pose_" + label); act.use_fake_user = True; arm.animation_data.action = act
    for b in arm.pose.bones: b.keyframe_insert("rotation_quaternion", frame=1); b.keyframe_insert("location", frame=1)
    for b in arm.pose.bones: b.matrix_basis.identity()
    sc.frame_set(1); err = max(abs(b.matrix[i][j] - want[b.name][i][j]) for b in arm.pose.bones for i in range(4) for j in range(4)); log(f"pose {label}: largest difference after playback {err:.1e}"); assert err < 1e-3, label
arm.animation_data.action = bpy.data.actions["Pose_Alert"]; sc.frame_start = sc.frame_end = 1; sc.frame_set(1)
# a lit, framed scene to open into
stage.studio((0, 0, 2.2), 1.25, .32); stage.mesh("Floor", [(-60, -60, 0), (60, -60, 0), (60, 60, 0), (-60, 60, 0)], np.array([[0, 1, 2, 3]]), mat=stage.clay("Floor", (.16, .16, .16), .85))
stage.camera((9.6, -11.8, 2.5), (1.0, -.1, 2.35), 34)
st = bpy.data.collections.new("Studio"); sc.collection.children.link(st)
for o in list(sc.objects):
    if o is not arm and o not in obs:
        for c in list(o.users_collection): c.objects.unlink(o)
        st.objects.link(o)
for s in bpy.data.screens:
    for a in s.areas:
        for sp in a.spaces:
            if sp.type == "VIEW_3D": sp.shading.type = "MATERIAL"; sp.clip_end = 2000; sp.region_3d.view_perspective = "CAMERA"
arm.hide_set(False); select([arm]); sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = 1920, 1080, 100; sc.cycles.samples = 128
bpy.ops.outliner.orphans_purge(do_recursive=True) if hasattr(bpy.ops.outliner, "orphans_purge") else None
p = os.path.join(out, "Dragon.blend"); bpy.ops.wm.save_as_mainfile(filepath=p, compress=True); bpy.ops.file.make_paths_relative(); bpy.ops.wm.save_mainfile(compress=True)
if os.path.exists(p + "1"): os.remove(p + "1")                        # the backup of the save a moment ago
log("blend saved")
