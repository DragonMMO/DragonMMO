"""Showcase renders from the finished .blend file. beauty.py -- Goat.blend outdir three|poses|buck|herd|dragon [percent] [samples] [Dragon.blend]"""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *  # noqa: F403
import bpy, stage, world
from mathutils import Vector
src, out, shot = argv[:3]; pct = int(argv[3]) if len(argv) > 3 else 50; smp = int(argv[4]) if len(argv) > 4 else 64; big = argv[5] if len(argv) > 5 else None; t0 = time.time(); sc = stage.reset()
GAME = 1.7                                                                 # so much larger than its model is a dragon in the game (SCALE in crates/flight/src/anatomy.rs)


def bring(path, name, action, loc, turn=0, size=1.0):
    """An animal of its own out of a .blend."""
    with bpy.data.libraries.load(path) as (f, t): t.collections = [name]; t.actions = [action]
    c = t.collections[0]; sc.collection.children.link(c); arm = next(o for o in c.all_objects if o.type == "ARMATURE"); arm.animation_data.action = t.actions[0]; arm.location = (loc[0], loc[1], float(np.ravel(world.top(np.array(loc[0]), np.array(loc[1])))[0]) if len(loc) < 3 else loc[2]); arm.rotation_euler.z = np.radians(turn); arm.scale = (size,) * 3; arm.hide_render = True; return arm


goat = lambda form, pose, loc, turn=0, size=1.0: bring(src, file(form), f"{form}_{pose}", loc, turn, size)
def head(arm): bpy.context.view_layer.update(); b = arm.evaluated_get(bpy.context.evaluated_depsgraph_get()).pose.bones["head"]; return arm.matrix_world @ b.tail


def shoot(cam, tgt, lens, fs, focus):
    c = stage.camera(cam, tgt, lens); c.data.dof.use_dof = fs is not None
    if fs: c.data.dof.aperture_fstop = fs; c.data.dof.focus_distance = (Vector(focus) - Vector(cam)).dot((Vector(tgt) - Vector(cam)).normalized())
    sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = 2560, 1440, pct; sc.cycles.samples = smp; sc.cycles.max_bounces = 10; sc.cycles.transparent_max_bounces = 16; sc.cycles.sample_clamp_indirect = 6; sc.render.image_settings.file_format = "PNG"; sc.render.filepath = os.path.join(out, f"goat_{shot}.png"); bpy.ops.render.render(write_still=True); print(shot, "rendered", round(time.time() - t0, 1), "s", flush=True)


def plain(y=0): stage.studio((0, y, .5), .42, .42); stage.mesh("floor", [(-30, -30, 0), (30, -30, 0), (30, 30, 0), (-30, 30, 0)], np.array([[0, 1, 2, 3]]), mat=stage.clay("f", (.16, .16, .16), .85))


if shot == "herd":
    a = goat("Doe", "Alert", (.20, -2.45), 30); goat("Kid", "Rest", (-.45, -2.95), 55); goat("Buck", "Rest", (1.35, -1.25), 38); goat("Doe", "Graze", (-1.35, -1.45), -42); goat("Kid", "Alert", (2.25, .35), -30); goat("Doe", "Rest", (-.75, 1.5), 75)
    world.build((30, 96), seeds=False); sc.view_settings.exposure = .62; shoot((1.55, -7.0, .95), (.22, -1.6, .66), 46, 5.6, head(a))
elif shot == "three":                                                      # side by side, as they are at rest
    for f, y in (("Buck", -1.12), ("Doe", .42), ("Kid", 1.50)): goat(f, "Rest", (0, y, 0))
    plain(); shoot((7.4, -.10, .95), (0, -.10, .70), 66, None, None)
elif shot == "poses":                                                      # each of them grazing in front and running behind
    for f, y in (("Buck", -1.15), ("Doe", .45), ("Kid", 1.55)): goat(f, "Graze", (1.0, y, 0)); goat(f, "Run", (-1.2, y - .10, 0))
    plain(); shoot((7.6, -1.9, 2.30), (0, .02, .58), 52, None, None)
elif shot == "buck":
    a = goat("Buck", "Alert", (0, -2.4), -34); goat("Doe", "Graze", (-3.3, -1.0), 60); world.build((34, 128), seeds=False); sc.view_settings.exposure = .66; h = head(a); shoot(h + Vector((1.95, -2.05, .10)), h + Vector((.02, .30, .07)), 52, 4.0, h + Vector((.03, .12, .12)))
elif shot == "dragon":                                                     # in the size they have beside a grown dragon in the game
    z = 1 / GAME; bring(big, "Dragon", "Pose_Calm", (0, 1.5, 0)); a = goat("Doe", "Run", (1.15, -4.25), 10, z); goat("Buck", "Run", (-.70, -3.55), -6, z); goat("Kid", "Run", (1.75, -3.35), 4, z); goat("Doe", "Run", (.95, -5.75), -10, z)
    world.build((28, 104), seeds=False); sc.view_settings.exposure = .74; shoot((6.9, -7.2, .66), (.35, -2.50, 1.86), 31, 8.0, head(a))
