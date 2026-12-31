"""Showcase renders from the finished .blend files. beauty.py -- Sheep.blend Dragon.blend outdir flock|ram|dragon [percent] [samples]"""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *  # noqa: F403
import bpy, stage, world
from mathutils import Vector
src, big, out, shot = argv[:4]; pct = int(argv[4]) if len(argv) > 4 else 50; smp = int(argv[5]) if len(argv) > 5 else 64; t0 = time.time(); sc = stage.reset()
GAME = 1.7                                                                 # so much larger than its model is a dragon in the game (SCALE in crates/flight/src/anatomy.rs)


def bring(path, name, action, loc, turn=0, size=1.0):
    """An animal of its own out of a .blend."""
    with bpy.data.libraries.load(path) as (f, t): t.collections = [name]; t.actions = [action]
    c = t.collections[0]; sc.collection.children.link(c); arm = next(o for o in c.all_objects if o.type == "ARMATURE"); arm.animation_data.action = t.actions[0]; arm.location = (loc[0], loc[1], float(world.top(np.array(loc[0]), np.array(loc[1]))) if len(loc) < 3 else loc[2]); arm.rotation_euler.z = np.radians(turn); arm.scale = (size,) * 3; arm.hide_render = True; return arm


sheep = lambda form, pose, loc, turn=0, size=1.0: bring(src, "Sheep" + ("" if form == "Ewe" else form), f"{form}_{pose}", loc, turn, size)
def head(arm): bpy.context.view_layer.update(); b = arm.evaluated_get(bpy.context.evaluated_depsgraph_get()).pose.bones["head"]; return arm.matrix_world @ b.tail


def shoot(cam, tgt, lens, fs, focus):
    c = stage.camera(cam, tgt, lens); c.data.dof.use_dof = True; c.data.dof.aperture_fstop = fs; c.data.dof.focus_distance = (Vector(focus) - Vector(cam)).dot((Vector(tgt) - Vector(cam)).normalized())
    sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = 2560, 1440, pct; sc.cycles.samples = smp; sc.cycles.max_bounces = 10; sc.cycles.transparent_max_bounces = 16; sc.cycles.sample_clamp_indirect = 6; sc.render.image_settings.file_format = "PNG"; sc.render.filepath = os.path.join(out, f"sheep_{shot}.png"); bpy.ops.render.render(write_still=True); print(shot, "rendered", round(time.time() - t0, 1), "s", flush=True)


if shot == "flock":
    a = sheep("Ewe", "Alert", (.15, -2.55), 28); sheep("Lamb", "Rest", (-.55, -2.95), 52); sheep("Ram", "Rest", (1.25, -1.15), 34); sheep("Ewe", "Graze", (-1.35, -1.35), -38); sheep("Ewe", "Graze", (-.55, 1.6), 100); sheep("Lamb", "Alert", (2.15, .55), -30); sheep("Ewe", "Rest", (3.1, 2.3), 70)
    world.build((30, 96), seeds=False); sc.view_settings.exposure = .62; shoot((1.55, -7.0, .95), (.18, -1.6, .60), 48, 5.6, head(a))
elif shot == "ram":
    a = sheep("Ram", "Alert", (0, -2.4), -34); sheep("Ewe", "Graze", (-1.5, .3), 60); world.build((32, 98), seeds=False); sc.view_settings.exposure = .66; h = head(a); shoot(h + Vector((1.55, -1.65, .06)), h + Vector((-.02, .22, .0)), 58, 4.0, h + Vector((.03, .12, .12)))
elif shot == "dragon":                                                     # in the size they have beside a grown dragon in the game
    z = 1 / GAME; bring(big, "Dragon", "Pose_Calm", (0, 1.5, 0)); a = sheep("Ewe", "Run", (1.15, -4.25), 10, z); sheep("Ram", "Run", (-.70, -3.55), -6, z); sheep("Lamb", "Run", (1.75, -3.35), 4, z); sheep("Ewe", "Run", (.95, -5.75), -10, z)
    world.build((28, 104), seeds=False); sc.view_settings.exposure = .74; shoot((6.9, -7.2, .66), (.35, -2.50, 1.86), 31, 8.0, head(a))
