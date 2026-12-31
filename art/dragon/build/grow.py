"""One slider from hatchling to adult, and one from male to female.
grow.py -- prep formdir                        (with DRAGON_FORM) stores the vertices and joints of that form, in the order the exported meshes use
grow.py -- blend babydir herdir outdir texdir   adds the sliders to outdir/Dragon.blend
grow.py -- glb babydir herdir outdir            writes DragonBaby.glb, DragonFemale.glb and DragonGrowth.glb from that .blend

Growth g runs from 0 (hatchling, 5 kg) to 1 (adult, 1000 kg). Mass is 5 * 200^g, size is the cube root of mass, and everything
else is a straight blend: vertices, normals, joint positions and textures. Bone names, parents and rest rotations never change.
Hatchlings of both sexes look alike, so what makes a female comes in with growth."""
import sys, os, time, shutil, json, struct
sys.path.insert(0, os.path.dirname(__file__))
import bpy
import numpy as np
from mathutils import Matrix, Vector
import stage, assemble, rig, shape, baby, detail
OBS = ("Dragon_Skin", "Dragon_Tongue", "Dragon_Wings", "Dragon_Hard", "Dragon_Eye_L", "Dragon_Eye_R"); RIG = "Dragon_Rig"
t0 = time.time(); log = lambda *a: print(f"[{time.time() - t0:5.1f}s]", *a, flush=True)


def prep(O):
    assert shape.FORM; stage.reset(); A = assemble.build(O, "none"); d = {}
    for o in (A["skin"], A["tongue"], A["wing"], A["hard"], *A["eyes"]):
        me = o.data; vi = np.empty(len(me.loops), np.int32); me.loops.foreach_get("vertex_index", vi); d[o.name] = rig.coords(o)[np.unique(vi)]
    T = rig.bone_table(); d["bones"] = np.array(list(T)); d["joints"] = np.array([T[n][0] for n in T]); np.savez(os.path.join(O, "form.npz"), **d); log("stored", {k: len(v) for k, v in d.items()})


def load(O):
    d = np.load(os.path.join(O, "form.npz")); return {k: d[k] for k in OBS}, {str(n): j for n, j in zip(d["bones"], d["joints"])}


def offsets(arm, J):
    """How far every joint sits from the adult's. Trunk, legs and wings do not move, so flight and gait carry over unchanged."""
    D = {}
    for b in arm.data.bones:
        d = np.array(J[b.name]) - np.array(b.head_local); still = b.name.startswith(("root", "pelvis", "spine", "clavicle", "upperarm", "forearm", "hand", "thigh", "shin", "foot", "wing"))
        if still: assert np.linalg.norm(d) < (.08 if "web" in b.name else .02), (b.name, d); d = d * 0
        D[b.name] = d
    return D


def weights(ob):
    n = [g.name for g in ob.vertex_groups]; W = np.zeros((len(ob.data.vertices), len(n)))
    for v in ob.data.vertices:
        for g in v.groups: W[v.index, g.group] = g.weight
    return n, W / W.sum(1, keepdims=True)


def drive(owner, path, expr, arm, idx=-1):
    f = owner.driver_add(path, idx) if idx >= 0 else owner.driver_add(path); dr = f.driver; dr.type = "SCRIPTED"
    for v, p in (("g", '["Growth"]'), ("her", '["Female"]'), ("real", '["Real Size"]')):
        if v in expr.replace("smooth", ""): q = dr.variables.new(); q.name = v; q.targets[0].id = arm; q.targets[0].data_path = p
    dr.expression = expr


def revive():
    """Blender gives up on a driver that is looked at half made. Handing it its expression again wakes it."""
    for ids in (bpy.data.objects, bpy.data.shape_keys, [m.node_tree for m in bpy.data.materials]):
        for i in ids:
            for f in (i.animation_data.drivers if i and i.animation_data else ()): f.driver.expression = f.driver.expression; f.driver.is_valid = True
    bpy.context.view_layer.update()


def curves(act): return act.layers[0].strips[0].channelbags[0].fcurves


def slider(arm, forms):
    """Shape keys, joint offsets and size, all driven by arm["Growth"] and arm["Female"]. forms: name -> (vertices, joints, driver)."""
    for n, v, tip in (("Growth", 1.0, "0 = hatchling, 1 = adult"), ("Female", 0.0, "0 = male, 1 = female"), ("Real Size", 1.0, "1 = true size, 0 = every age drawn as large as the adult")):
        arm[n] = v; arm.id_properties_ui(n).update(min=0.0, max=1.0, soft_min=0.0, soft_max=1.0, default=v, description=tip); arm.property_overridable_library_set(f'["{n}"]', True)
    D = {f: offsets(arm, J) for f, (_, J, _) in forms.items()}
    for n in OBS:
        o = bpy.data.objects[n]; me = o.data; names, W = weights(o); o.shape_key_add(name="Adult", from_mix=False)
        for f, (V, _, expr) in forms.items():
            assert len(me.vertices) == len(V[n]), (n, len(me.vertices), len(V[n])); k = o.shape_key_add(name=f, from_mix=False); k.data.foreach_set("co", (V[n] - W @ np.array([D[f][x] for x in names])).astype(np.float32).ravel())
            k.value = 0; drive(k, "value", expr, arm)
    # joints: an Action constraint adds the offset under whatever pose is playing, and leaves every animation channel free
    move = {f: [b.name for b in arm.data.bones if np.linalg.norm(E[b.name] - (E[b.parent.name] if b.parent else 0)) > 1e-6] for f, E in D.items()}
    bpy.ops.object.select_all(action="DESELECT"); bpy.context.view_layer.objects.active = arm; arm.select_set(True); bpy.ops.object.mode_set(mode="EDIT")
    for n in sum(move.values(), []): arm.data.edit_bones[n].use_connect = False              # a connected bone cannot leave its parent's tip
    bpy.ops.object.mode_set(mode="OBJECT")
    keep = arm.animation_data.action if arm.animation_data else None; arm.animation_data_create()
    for pb in arm.pose.bones: pb.matrix_basis.identity()
    for form, E in D.items():
        label = "Growth" if form == "Baby" else form; act = bpy.data.actions.new(label + "_Joints"); act.use_fake_user = True; arm.animation_data.action = act
        for n in move[form]:
            b = arm.data.bones[n]; pb = arm.pose.bones[n]; d = E[n] - (E[b.parent.name] if b.parent else 0); loc = b.matrix_local.to_3x3().inverted() @ Vector(d)
            for f, l in ((1, Vector()), (2, loc)): pb.location = l; pb.keyframe_insert("location", frame=f)
            pb.location = (0, 0, 0); pb.lock_location = (True,) * 3
        for f in curves(act):
            for k in f.keyframe_points: k.interpolation = "LINEAR"
        slot = arm.animation_data.action_slot
        for n in move[form]:
            c = arm.pose.bones[n].constraints.new("ACTION"); c.name = label; c.action = act; c.action_slot = slot; c.frame_start, c.frame_end = 1, 2; c.use_eval_time = True; c.mix_mode = "BEFORE_SPLIT"; drive(c, "eval_time", forms[form][2], arm)
        arm.animation_data.action = None
    arm.animation_data.action = keep
    for i in range(3): drive(arm, "scale", "1 + real * (pow(200, (g - 1) / 3) - 1)", arm, i)
    for f, E in D.items(): log(f, "joints that move:", len(move[f]), "furthest", {k: round(float(np.linalg.norm(E[k])), 3) for k in sorted(E, key=lambda k: -np.linalg.norm(E[k]))[:4]})


def check(arm, B, F):
    """The bind pose must be the straight blend of the male, the fitted hatchling B and the fitted female F at every age."""
    revive(); act = arm.animation_data.action; arm.animation_data.action = None; real = arm["Real Size"]
    for pb in arm.pose.bones: pb.matrix_basis.identity()
    for g, her, size in ((0.0, 0.0, 0.0), (0.0, 1.0, 1.0), (1.0, 0.0, 1.0), (1.0, 1.0, 1.0), (.5, 1.0, 0.0), (.3, .6, 1.0)):
        arm["Growth"], arm["Female"], arm["Real Size"] = g, her, size; arm.update_tag(); bpy.context.scene.frame_set(1); dg = bpy.context.evaluated_depsgraph_get(); k = 200 ** ((g - 1) / 3) if size else 1.0; worst = 0
        for n in OBS:
            o = bpy.data.objects[n].evaluated_get(dg); me = o.to_mesh(); q = np.empty(len(me.vertices) * 3, np.float32); me.vertices.foreach_get("co", q); q = q.reshape(-1, 3) @ np.array(o.matrix_world.to_3x3()).T; worst = max(worst, np.abs(q - k * (g * (her * F[n] + (1 - her) * rig.coords(bpy.data.objects[n])) + (1 - g) * B[n])).max()); o.to_mesh_clear()
        log(f"growth {g:.1f}, female {her:.1f}, real size {size:.0f}: largest error {1e3 * worst:.3f} mm"); assert worst < 1e-3
    arm["Growth"], arm["Female"], arm["Real Size"] = 1.0, 0.0, real; arm.animation_data.action = act; arm.update_tag(); bpy.context.scene.frame_set(1)


def blend_materials(TD, arm):
    """Every texture is mixed with the female's and the hatchling's by the same sliders."""
    for name in assemble.SETS:
        m = bpy.data.materials["M_Dragon_" + name]; nt = m.node_tree; N = nt.nodes; L = nt.links.new; val = N.new("ShaderNodeValue"); val.name = val.label = "Baby"; val.location = (-1000, 500); drive(val.outputs[0], "default_value", "1 - g", arm); her = N.new("ShaderNodeValue"); her.name = her.label = "Female"; her.location = (-1000, 380); drive(her.outputs[0], "default_value", "her", arm)
        for t in [n for n in N if n.type == "TEX_IMAGE"]:
            to = [l.to_socket for l in t.outputs[0].links]; last = t.outputs[0]; more = []
            for i, (form, by) in enumerate((("Female", her), ("Baby", val))):
                q = N.new("ShaderNodeTexImage"); q.image = bpy.data.images.load(os.path.join(TD, os.path.basename(bpy.path.abspath(t.image.filepath)).replace("T_Dragon_", f"T_Dragon{form}_")), check_existing=True); q.image.colorspace_settings.name = t.image.colorspace_settings.name; q.location = (t.location[0] + 40 * i, t.location[1] - 100 * (i + 1)); more.append(q)
                mx = N.new("ShaderNodeMix"); mx.data_type = "RGBA"; mx.location = (t.location[0] + 280 + 60 * i, t.location[1] - 60 * (i + 1)); L(by.outputs[0], mx.inputs[0]); L(last, mx.inputs[6]); L(q.outputs[0], mx.inputs[7]); last = mx.outputs[2]
            for s in to: L(last, s)
            if name == "Eye":                                    # squeeze both pictures sideways so their pupils have the same width at every age
                uv = N.new("ShaderNodeUVMap"); uv.uv_map = "UVMap"; sp = N.new("ShaderNodeSeparateXYZ"); L(uv.outputs[0], sp.inputs[0])
                def math(op, *a):
                    n = N.new("ShaderNodeMath"); n.operation = op
                    for i, x in enumerate(a):
                        if isinstance(x, (int, float)): n.inputs[i].default_value = x
                        else: L(x, n.inputs[i])
                    return n.outputs[0]
                x = math("SUBTRACT", sp.outputs[0], .5); ax = math("ABSOLUTE", x); R = .27; young = detail.PUPIL["Baby"]; w = math("ADD", .036, math("MULTIPLY", val.outputs[0], young - .036))
                for node, w0 in ((t, .036), (more[0], .036), (more[1], young)):
                    k = math("DIVIDE", R - w0, math("SUBTRACT", R, w)); far = math("ADD", w0, math("MULTIPLY", math("SUBTRACT", ax, w), k)); inside = math("MULTIPLY", ax, math("DIVIDE", w0, w)); near = math("LESS_THAN", ax, w); beyond = math("GREATER_THAN", ax, R)
                    y = math("ADD", math("MULTIPLY", near, inside), math("MULTIPLY", math("SUBTRACT", 1, near), far)); y = math("ADD", math("MULTIPLY", beyond, ax), math("MULTIPLY", math("SUBTRACT", 1, beyond), y)); u = math("ADD", .5, math("MULTIPLY", y, math("SIGN", x)))
                    c = N.new("ShaderNodeCombineXYZ"); L(u, c.inputs[0]); L(sp.outputs[1], c.inputs[1]); L(c.outputs[0], node.inputs[0])
    log("materials blended")


def add_poses(arm):
    import poses
    keep = arm.animation_data.action
    for label, fn in (("Sit", "sit"), ("Play", "play")):
        arm.animation_data.action = None; P = rig.Pose(arm); getattr(poses, fn)(P); act = bpy.data.actions.new("Pose_" + label); act.use_fake_user = True; arm.animation_data.action = act
        for b in arm.pose.bones: b.keyframe_insert("rotation_quaternion", frame=1); b.keyframe_insert("location", frame=1)
        for b in arm.pose.bones: b.matrix_basis.identity()
    arm.animation_data.action = keep; bpy.context.scene.frame_set(1)


def blend(O, H, out, tex):
    TD = os.path.join(out, "textures")
    for f in sorted(os.listdir(tex)):
        if f.startswith(("T_DragonBaby_", "T_DragonFemale_")): shutil.copyfile(os.path.join(tex, f), os.path.join(TD, f))
    p = os.path.join(out, "Dragon.blend"); bpy.ops.wm.open_mainfile(filepath=p); arm = bpy.data.objects[RIG]; assert "Growth" not in arm, "this .blend already has the sliders: run export.py first"
    B, F = load(O), load(H); add_poses(arm); slider(arm, {"Baby": (*B, "1 - g"), "Female": (*F, "g * her")}); check(arm, B[0], F[0]); blend_materials(TD, arm)
    revive(); dead = [f.data_path for i in (*bpy.data.objects, *bpy.data.shape_keys, *(m.node_tree for m in bpy.data.materials)) if i and i.animation_data for f in i.animation_data.drivers if not f.driver.is_valid]; assert not dead, dead
    bpy.ops.file.make_paths_relative(); bpy.ops.wm.save_mainfile(compress=True)
    if os.path.exists(p + "1"): os.remove(p + "1")
    log("blend saved")


def plain(obs, TD, form, half):
    """Swaps in materials every engine understands: one picture per channel, occlusion attached."""
    ao = bpy.data.node_groups.new("glTF Material Output", "ShaderNodeTree"); ao.interface.new_socket("Occlusion", in_out="INPUT", socket_type="NodeSocketFloat")
    for m in list(bpy.data.materials): m.name = "old_" + m.name
    M = {n: assemble.material(n, TD, form=form) for n in assemble.SETS}
    for o in obs:
        for i, s in enumerate(o.material_slots): o.data.materials[i] = M[s.material.name.split(".")[0].split("_")[-1]]
    for m in M.values():
        nt = m.node_tree
        for n in list(nt.nodes):
            if n.type == "TEX_IMAGE" and half and n.image.size[0] > 1024: q = n.image.copy(); q.scale(q.size[0] // 2, q.size[1] // 2); q.pack(); n.image = q
            if n.type == "SEPARATE_COLOR": g = nt.nodes.new("ShaderNodeGroup"); g.node_tree = ao; nt.links.new(n.outputs[0], g.inputs[0])


def export(path, arm, obs, **kw):
    bpy.ops.object.select_all(action="DESELECT"); [o.select_set(True) for o in (arm, *obs)]; bpy.context.view_layer.objects.active = arm
    bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", use_selection=True, export_yup=True, export_skins=True, export_influence_nb=4, export_all_influences=False, **kw); log(os.path.basename(path), round(os.path.getsize(path) / 1e6, 1), "MB")


def chunks(path):
    b = bytearray(open(path, "rb").read()); n = struct.unpack("<I", b[12:16])[0]; return b, json.loads(b[20:20 + n]), 28 + n


def finish(growth_glb, *others):
    """All files split every quad along the male's diagonal, and the growth file rests as the adult."""
    b, jb, ob = chunks(growth_glb); mesh = {x["name"]: jb["meshes"][x["mesh"]] for x in jb["nodes"] if "mesh" in x}
    def span(j, o, i): c = j["accessors"][i]; v = j["bufferViews"][c["bufferView"]]; k = o + v.get("byteOffset", 0) + c.get("byteOffset", 0); return c["componentType"], k, k + c["count"] * {5123: 2, 5125: 4}[c["componentType"]]
    for path in others:
        a, ja, oa = chunks(path)
        for x in ja["nodes"]:
            for p, q in zip(ja["meshes"][x["mesh"]]["primitives"], mesh[x["name"]]["primitives"]) if "mesh" in x else ():
                t, k, e = span(ja, oa, p["indices"]); u, m, f = span(jb, ob, q["indices"]); assert t == u and e - k == f - m; a[k:e] = b[m:f]
        open(path, "wb").write(a)
    for x in jb["nodes"]:
        if x["name"] == RIG: x.pop("scale", None)
    for m in jb["meshes"]: m["weights"] = [0.0]
    t = json.dumps(jb, separators=(",", ":")).encode(); t += b" " * (-len(t) % 4); r = b[ob - 8:]; open(growth_glb, "wb").write(b[:8] + struct.pack("<III", 20 + len(t) + len(r), len(t), 0x4E4F534A) + t + r)


def opened(out):
    bpy.ops.wm.open_mainfile(filepath=os.path.join(out, "Dragon.blend")); arm = bpy.data.objects[RIG]; arm.animation_data.action = None
    for pb in arm.pose.bones: pb.matrix_basis.identity()
    return arm, [bpy.data.objects[n] for n in OBS]


def alone(O, out, form, size, half):
    """One form at true size in a file of its own, vertex for vertex and bone for bone the male."""
    TD = os.path.join(out, "textures"); V, J = load(O); arm, obs = opened(out); D = offsets(arm, J)
    for o in obs: o.shape_key_clear(); o.data.vertices.foreach_set("co", (V[o.name] * size).astype(np.float32).ravel()); o.data.update()
    for pb in arm.pose.bones: [pb.constraints.remove(c) for c in list(pb.constraints)]
    arm.driver_remove("scale"); arm.scale = (1, 1, 1); [arm.pop(k) for k in ("Growth", "Female", "Real Size")]
    bpy.context.view_layer.objects.active = arm; bpy.ops.object.mode_set(mode="EDIT"); R = {b.name: (b.matrix.to_3x3(), np.array(b.head), b.length) for b in arm.data.edit_bones}
    for b in arm.data.edit_bones: b.use_connect = False
    for b in arm.data.edit_bones: r, h, l = R[b.name]; b.length = l * size; b.matrix = Matrix.Translation(Vector((h + D[b.name]) * size)) @ r.to_4x4()
    bpy.ops.object.mode_set(mode="OBJECT"); turn = max(max(abs(x) for row in (arm.data.bones[n].matrix_local.to_3x3() - R[n][0]) for x in row) for n in R); log(f"largest change of a rest rotation {turn:.1e}"); assert turn < 1e-4
    plain(obs, TD, form, half); export(os.path.join(out, f"Dragon{form}.glb"), arm, obs, export_animations=False)


def glb(O, H, out):
    """DragonBaby.glb, DragonFemale.glb, and DragonGrowth.glb: the male with a "Baby" morph and a "Growth" clip."""
    TD = os.path.join(out, "textures"); alone(O, out, "Baby", baby.SIZE, False); alone(H, out, "Female", 1.0, True)
    arm, obs = opened(out); arm["Real Size"] = 1.0; arm.pop("Female")
    for o in obs: o.shape_key_remove(o.data.shape_keys.key_blocks["Female"])
    for pb in arm.pose.bones: [pb.constraints.remove(c) for c in list(pb.constraints) if c.name == "Female"]
    act = bpy.data.actions.new("Growth"); arm.animation_data.action = act; sc = bpy.context.scene; sc.render.fps = 30
    for g, f in ((0.0, 1), (1.0, 121)): arm["Growth"] = g; arm.keyframe_insert('["Growth"]', frame=f)
    for c in curves(act):
        for k in c.keyframe_points: k.interpolation = "LINEAR"
    for a in list(bpy.data.actions):
        if a.name.startswith("Pose_"): bpy.data.actions.remove(a)
    sc.frame_start, sc.frame_end = 1, 121; sc.frame_set(121); sc.name = "Growth"; plain(obs, TD, "", True)
    export(os.path.join(out, "DragonGrowth.glb"), arm, obs, export_animations=True, export_animation_mode="SCENE", export_anim_scene_split_object=False, export_force_sampling=True, export_frame_range=True, export_anim_slide_to_zero=True, export_morph=True, export_morph_normal=True, export_rest_position_armature=True, export_optimize_animation_size=True)
    finish(*[os.path.join(out, f"Dragon{f}.glb") for f in ("Growth", "Baby", "Female")]); log("done")


if __name__ == "__main__":
    a = sys.argv[sys.argv.index("--") + 1:]; {"prep": prep, "blend": blend, "glb": glb}[a[0]](*a[1:])
