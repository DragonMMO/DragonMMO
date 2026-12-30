"""Showcase renders. beauty.py -- workdir texdir outdir shot [percent] [samples]"""
import sys, os, time
sys.path.insert(0, os.path.dirname(__file__))
import numpy as np, bpy
import stage, assemble, rig, shape, poses, world
a = sys.argv[sys.argv.index("--") + 1:]; W, tex, out, shot = a[:4]; pct = int(a[4]) if len(a) > 4 else 50; smp = int(a[5]) if len(a) > 5 else 96
SHOT = {  # pose, camera, target, lens, f-stop, sun (elevation, azimuth), size, lift
    "perch": ("perch", (9.8, -10.6, .75), (1.15, -.1, 2.62), 31.5, 4.0, (28, 78), (2560, 1440), 0),
    "portrait": ("perch", (3.6, -5.6, 3.7), (.10, -2.98, 3.86), 54, 2.8, (30, 95), (2560, 1440), 0),
    "calm": ("calm", (-9.6, -8.8, 2.1), (.25, .4, 2.25), 38, 4.0, (30, 196), (2560, 1440), 0),
    "glide": ("glide", (9.2, -12.6, 5.0), (1.5, -.3, 7.9), 34, 5.6, (34, 118), (2560, 1440), 5.6)}
t = time.time(); sc = stage.reset(); A = assemble.build(W, tex); rig.bind(shape.build(), A)
if os.environ.get("SUN"): SHOT[shot] = (*SHOT[shot][:5], tuple(map(float, os.environ["SUN"].split(","))), *SHOT[shot][6:])
if os.environ.get("CAM"): q = [tuple(map(float, x.split(","))) for x in os.environ["CAM"].split(";")]; SHOT[shot] = (SHOT[shot][0], q[0], q[1], q[2][0], *SHOT[shot][4:])
tag = os.environ.get("TAG", "")
pose, cam, tgt, lens, fs, sun, size, lift = SHOT[shot]; getattr(poses, pose)(rig.Pose(A["arm"])); A["arm"].hide_render = True; A["arm"].location.z = lift; A["arm"].rotation_euler = (0, .20, 0) if lift else (0, 0, 0)
world.build(sun, ground=lift == 0); sc.view_settings.exposure = float(os.environ.get("EXPO", .68))
c = stage.camera(cam, tgt, lens); c.data.dof.use_dof = True; c.data.dof.aperture_fstop = fs
bpy.context.view_layer.update(); hb = A["arm"].pose.bones["head"]; f = A["arm"].matrix_world @ hb.head.lerp(hb.tail, .45); fw = c.matrix_world.to_3x3() @ __import__("mathutils").Vector((0, 0, -1)); c.data.dof.focus_distance = (f - c.location).dot(fw)
sc.cycles.max_bounces = 10; sc.cycles.diffuse_bounces = 5; sc.cycles.transparent_max_bounces = 16; sc.cycles.sample_clamp_indirect = 6
sc.render.resolution_x, sc.render.resolution_y = size; sc.render.resolution_percentage = pct; sc.cycles.samples = smp
p = os.path.join(out, f"dragon_{shot}{tag}"); sc.render.image_settings.file_format = "OPEN_EXR_MULTILAYER" if False else "PNG"
# a touch of bloom on the highlights
ng = bpy.data.node_groups.new("comp", "CompositorNodeTree"); sc.compositing_node_group = ng; ng.interface.new_socket("Image", in_out="OUTPUT", socket_type="NodeSocketColor")
rl = ng.nodes.new("CompositorNodeRLayers"); go = ng.nodes.new("NodeGroupOutput"); gl = ng.nodes.new("CompositorNodeGlare"); ng.links.new(rl.outputs["Image"], gl.inputs["Image"])
for k, val in (("Type", "Bloom"), ("Threshold", 1.6), ("Strength", .18), ("Size", .5)):
    try: gl.inputs[k].default_value = val
    except Exception as e: print("glare", k, e)
ng.links.new(gl.outputs["Image"], go.inputs[0])
print("focus", round(c.data.dof.focus_distance, 2)); print("scene ready", round(time.time() - t, 1), "s"); sc.render.filepath = p + ".png"; bpy.ops.render.render(write_still=True); print(shot, "rendered", round(time.time() - t, 1), "s")
