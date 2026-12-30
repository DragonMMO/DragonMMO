"""Shared Blender helpers: scene reset, mesh creation, studio lighting, GPU rendering."""
import bpy, math
import numpy as np
from mathutils import Vector


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = "CYCLES"
    p = bpy.context.preferences.addons["cycles"].preferences
    p.compute_device_type = "OPTIX"
    p.get_devices()
    for d in p.devices:
        d.use = d.type == "OPTIX"
    sc.cycles.device = "GPU"
    sc.cycles.use_denoising = True
    sc.cycles.denoiser = "OPENIMAGEDENOISE"
    sc.cycles.denoising_use_gpu = True
    sc.view_settings.view_transform = "AgX"
    return sc


def mesh(name, v, f, smooth=True, mat=None):
    me = bpy.data.meshes.new(name)
    v = np.asarray(v, np.float32)
    if isinstance(f, np.ndarray) and f.ndim == 2:
        n = f.shape[1]
        me.vertices.add(len(v)); me.vertices.foreach_set("co", v.ravel())
        me.loops.add(f.size); me.loops.foreach_set("vertex_index", f.astype(np.int32).ravel())
        me.polygons.add(len(f)); me.polygons.foreach_set("loop_start", np.arange(0, f.size, n, dtype=np.int32))
        me.update(calc_edges=True)
    else:
        me.from_pydata([tuple(map(float, q)) for q in v], [], [tuple(map(int, q)) for q in f])
    me.validate()
    if smooth:
        me.shade_smooth()
    ob = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(ob)
    if mat:
        me.materials.append(mat)
    return ob


def clay(name="clay", col=(.42, .40, .37), rough=.55):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*col, 1)
    b.inputs["Roughness"].default_value = rough
    return m


def light(kind, loc, target, energy, size=2.0, col=(1, 1, 1)):
    d = bpy.data.lights.new(kind, "AREA")
    d.energy, d.size, d.color = energy, size, col
    o = bpy.data.objects.new(kind, d)
    o.location = loc
    o.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    bpy.context.scene.collection.objects.link(o)
    return o


def studio(center=(0, 0, 1.5), scale=1.0, bg=.25):
    w = bpy.data.worlds.new("w"); bpy.context.scene.world = w
    w.use_nodes = True
    w.node_tree.nodes["Background"].inputs[0].default_value = (bg * .9, bg, bg * 1.1, 1)
    c = Vector(center); s = scale
    light("key", c + Vector((6, -7, 9)) * s, c, 2600 * s * s, 3 * s, (1, .95, .88))
    light("rim", c + Vector((-7, 6, 6)) * s, c, 2200 * s * s, 3 * s, (.80, .90, 1))
    light("fill", c + Vector((-7, -7, 2)) * s, c, 500 * s * s, 6 * s)


def camera(loc, target, lens=50):
    d = bpy.data.cameras.new("cam"); d.lens = lens
    o = bpy.data.objects.new("cam", d)
    o.location = loc
    o.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    bpy.context.scene.collection.objects.link(o)
    bpy.context.scene.camera = o
    return o


def render(path, w=1200, h=800, samples=48):
    sc = bpy.context.scene
    sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = w, h, 100
    sc.cycles.samples = samples
    sc.render.filepath = path
    sc.render.image_settings.file_format = "PNG"
    bpy.ops.render.render(write_still=True)
