"""Renders of the dragon growing up, and of the female. growth.py -- Dragon.blend outdir shot [percent] [samples] [first last]
shots: hatchling, family, stage0..stage3 (heads, drawn equally large), lineup (true sizes), film (frames of the growth film); sheet and cut put the finished pieces together.
female, female_glide, female_portrait, pair (she and the male). "her_" before stage0..stage3, lineup or sheet draws them with a female."""
import sys, os, time, math
sys.path.insert(0, os.path.dirname(__file__))
import bpy, numpy as np
from mathutils import Matrix, Vector
import stage, world, rig, poses, baby
MASS, NAME = (5, 50, 300, 1000), ("Hatchling", "Juvenile", "Subadult", "Adult"); grown = lambda m: math.log(m / 5) / math.log(200)
a = sys.argv[sys.argv.index("--") + 1:]; src, out, shot = a[:3]; pct = int(a[3]) if len(a) > 3 else 50; smp = int(a[4]) if len(a) > 4 else 64; t0 = time.time(); sc = stage.reset(); HER = shot.startswith("her_"); shot = shot.removeprefix("her_"); tag = "dragon_female_" if HER else "dragon_"


def dragon(g, real, pose, loc=(0, 0, 0), turn=0, her=HER):
    """A dragon of its own, from the .blend, at growth g."""
    with bpy.data.libraries.load(src) as (f, t): t.collections = ["Dragon"]; t.actions = [n for n in f.actions if n == "Pose_" + pose]
    c = t.collections[0]; sc.collection.children.link(c); arm = next(o for o in c.all_objects if o.type == "ARMATURE"); arm["Growth"], arm["Female"], arm["Real Size"] = g, float(her), real; arm.location = loc; arm.rotation_euler.z = math.radians(turn); arm.hide_render = True; arm.animation_data.action = None
    if t.actions: arm.animation_data.action = t.actions[0]
    else:                                                        # poses kept out of the .blend are struck here, on the adult's joints
        arm["Growth"], arm["Real Size"] = 1.0, 0.0; arm.location = (0, 0, 0); arm.rotation_euler.z = 0; arm.update_tag(); P = rig.Pose(arm); getattr(poses, pose.lower())(P); arm["Growth"], arm["Real Size"] = g, real; arm.location = loc; arm.rotation_euler.z = math.radians(turn)
    for o in arm.children:                                       # low sun on a thin sheet: hide the edges of its faces in the shade
        if o.type == "MESH" and "Wings" in o.name: o.shadow_terminator_geometry_offset, o.shadow_terminator_shading_offset = .1, 0
    arm.update_tag(); sc.frame_set(1); return arm


def head(arm, k=.45): b = arm.evaluated_get(bpy.context.evaluated_depsgraph_get()).pose.bones["head"]; return arm.matrix_world @ (b.head + b.matrix.to_3x3().col[1] * k)


def shoot(cam, tgt, lens, size, fs=None, focus=None, name=None, text=None):
    c = stage.camera(cam, tgt, lens); c.data.clip_start = .01
    if text:
        d = bpy.data.curves.new("label", "FONT"); d.body, d.size, d.align_x = text, .020, "LEFT"; o = bpy.data.objects.new("label", d); sc.collection.objects.link(o); o.parent = c; o.location = (-.235, .255, -1); m = bpy.data.materials.new("label"); m.use_nodes = True; e = m.node_tree.nodes.new("ShaderNodeEmission"); e.inputs[0].default_value = (.62, .66, .64, 1); m.node_tree.links.new(e.outputs[0], m.node_tree.nodes["Material Output"].inputs[0]); d.materials.append(m)
    if fs: c.data.dof.use_dof = True; c.data.dof.aperture_fstop = fs; c.data.dof.focus_distance = (Vector(focus) - Vector(cam)).dot((Vector(tgt) - Vector(cam)).normalized())
    sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = *size, pct; sc.cycles.samples = smp; sc.cycles.max_bounces = 10; sc.cycles.transparent_max_bounces = 16; sc.cycles.sample_clamp_indirect = 6; sc.render.image_settings.file_format = "PNG"; sc.render.filepath = os.path.join(out, (name or tag + shot) + ".png"); bpy.ops.render.render(write_still=True); print(shot, "rendered", round(time.time() - t0, 1), "s", flush=True)


def backdrop(turn=0, scale=1.25, centre=(0, 0, 1.9)):
    stage.studio(centre, scale, .30); x = np.linspace(-1, 1, 3) * 160; t = np.linspace(0, np.pi / 2, 14); y = np.r_[-120, 16 + 12 * np.sin(t), 28]; z = np.r_[0, 12 - 12 * np.cos(t), 120]
    v = np.array([(i, j, k) for j, k in zip(y, z) for i in x]); n = len(x); f = np.array([(r * n + q, r * n + q + 1, (r + 1) * n + q + 1, (r + 1) * n + q) for r in range(len(y) - 1) for q in range(n - 1)]); o = stage.mesh("backdrop", v, f, mat=stage.clay("backdrop", (.20, .215, .21), .9)); o.rotation_euler.z = -math.radians(turn)
    if turn:
        for l in [l for l in sc.objects if l.type == "LIGHT"]: l.location = Vector(centre) + Matrix.Rotation(-math.radians(turn), 3, "Z") @ (l.location - Vector(centre)); l.rotation_euler = (Vector(centre) - l.location).to_track_quat("-Z", "Y").to_euler()
    sc.view_settings.look = "AgX - Medium High Contrast"


if shot == "hatchling":
    arm = dragon(0, 1, "Sit", (0, 0, .02)); world.build((28, 104), seeds=False); sc.view_settings.exposure = .75; h = head(arm); shoot((.95, -1.70, .47), (.075, -.05, .375), 46, (2560, 1440), 4.0, h)
elif shot == "family":
    big = dragon(1, 1, "Tend"); h = head(big, 1.2); small = dragon(0, 1, "Gaze", (.25, h.y - 1.25, .02), 172); world.build((27, 112), seeds=False); sc.view_settings.exposure = .80; print("adult nose", h); shoot((5.6, -6.6, .80), (.1, -3.42, 1.12), 37, (2560, 1440), 5.6, head(small))
elif shot == "female":
    arm = dragon(1, 1, "Alert", (0, 0, 0), -4, True); world.build((29, 84), seeds=False); sc.view_settings.exposure = .70; shoot((9.9, -10.4, 1.05), (1.30, -.25, 2.70), 33.5, (2560, 1440), 5.6, head(arm))
elif shot == "female_glide":
    arm = dragon(1, 1, "Glide", (0, 0, 5.6), 0, True); arm.rotation_euler.y = -.30; world.build((36, 128), ground=False); sc.view_settings.exposure = .70; shoot((9.6, -13.2, 9.4), (.55, -.10, 7.55), 36, (2560, 1440), 5.6, head(arm))
elif shot == "female_portrait":
    arm = dragon(1, 1, "Calm", (0, 0, 0), 0, True); world.build((32, 98), seeds=False); sc.view_settings.exposure = .74; h = head(arm, .5); shoot(h + Vector((3.7, -2.5, .10)), h + Vector((.0, .30, -.10)), 62, (2560, 1440), 3.2, h)
elif shot == "pair":                                             # he and she, nose to nose
    him = dragon(1, 1, "Calm", (0, 3.80, 0), 14, False); her = dragon(1, 1, "Calm", (-1.70, -4.02, 0), 164, True); world.build((30, 100), seeds=False); sc.view_settings.exposure = .76; h, k = head(him, 1), head(her, 1); print("noses", h, k); m = (h + k) / 2; shoot((14.5, m.y - 1.0, 1.7), (0, m.y, 2.55), 40, (2560, 1440), 8.0, m)
elif shot[:5] == "stage":
    backdrop(); arm = dragon(grown(MASS[int(shot[5])]), 0, "Alert"); h = head(arm, .40); shoot(h + Vector((4.9, -5.6, .45)), h + Vector((.22, .10, .02)), 60, (960, 1100), text=f"{NAME[int(shot[5])]}   {MASS[int(shot[5])]} kg")
elif shot == "lineup":                                           # true sizes, youngest at the back
    x = 0; D = []
    for m in MASS:
        arm = dragon(grown(m), 1, "Calm"); dg = bpy.context.evaluated_depsgraph_get(); q = []
        for o in [o for o in arm.children if o.type == "MESH"]: e = o.evaluated_get(dg); me = e.to_mesh(); c = np.empty(len(me.vertices) * 3, np.float32); me.vertices.foreach_get("co", c); q.append((c.reshape(-1, 3) @ np.array(e.matrix_world.to_3x3()).T)[:, 1]); e.to_mesh_clear()
        q = np.concatenate(q); D.append((arm, x - q.max())); x += q.min() - q.max() - .55
    for arm, y in D: arm.location.y = y - (x + .55) / 2
    backdrop(turn=90, scale=2.4, centre=(0, 0, 1.6)); shoot((-60, 0, 4.2), (0, 0, 1.95), 36 * 60 / (abs(x) + 1.2), (3840, 900))
elif shot == "sheet":                                            # heads above, true sizes below
    def read(n): i = bpy.data.images.load(os.path.join(out, n + ".png")); q = np.empty(i.size[0] * i.size[1] * 4, np.float32); i.pixels.foreach_get(q); return q.reshape(i.size[1], i.size[0], 4)
    q = np.vstack([read(tag + "lineup"), np.hstack([read(f"{tag}stage{k}") for k in range(4)])]); i = bpy.data.images.new("sheet", q.shape[1], q.shape[0]); i.pixels.foreach_set(q.ravel()); i.file_format = "PNG"; i.filepath_raw = os.path.join(out, tag + "growth.png"); i.save(); print("sheet", q.shape)
elif shot == "cut":                                              # frames to film
    n = sorted(f for f in os.listdir(out) if f.startswith("film_") and f.endswith(".png")); ed = sc.sequence_editor_create(); S = ed.strips if hasattr(ed, "strips") else ed.sequences; q = S.new_image("film", os.path.join(out, n[0]), 1, 1); [q.elements.append(f) for f in n[1:]]
    sc.frame_start, sc.frame_end = 1, len(n); sc.render.fps = 30; w = bpy.data.images.load(os.path.join(out, n[0])).size; sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = w[0], w[1], 100; sc.view_settings.view_transform = "Standard"; r = sc.render.image_settings
    if hasattr(r, "media_type"): r.media_type = "VIDEO"
    r.file_format = "FFMPEG"; g = sc.render.ffmpeg; g.format, g.codec, g.constant_rate_factor = "MPEG4", "H264", "HIGH"; sc.render.filepath = os.path.join(out, "dragon_growth.mp4"); bpy.ops.render.render(animation=True); print("film", len(n), "frames")
elif shot == "film":
    backdrop(); arm = dragon(0, 1, "Alert"); first, last = int(a[5]), int(a[6]); N = 210; ease = lambda x: x * x * (3 - 2 * x)
    for f in range(first, last + 1):
        g = ease(min(max((f - 20) / (N - 50), 0), 1)); arm["Growth"] = g; arm.update_tag(); sc.frame_set(1); s = 200 ** ((g - 1) / 3); d = s ** .80; w = math.radians(-52 + 34 * f / N); q = Vector((.35 * s, -.55 * s, 2.35 * s)); shoot(q + Vector((-math.sin(w) * 15.5 * d, -math.cos(w) * 15.5 * d, 1.0 * d)), q, 38, (1280, 720), name=f"film_{f:04d}")
