"""The whole goat in Blender: both halves as one mesh, with one material."""
import os
from common import *  # noqa: F403
import bpy, stage, shape, detail, parts, bake  # noqa: F401  (the sheep's module takes the normals from our bake)
A = sheep("assemble"); triangles = A.triangles


def material(form, tex):
    pre = file(form); m = bpy.data.materials.new("M_" + pre); m.use_nodes = True; nt = m.node_tree; b = nt.nodes["Principled BSDF"]; b.location = (300, 0); b.inputs["Specular IOR Level"].default_value = .2
    def image(kind, y, color=False):
        n = nt.nodes.new("ShaderNodeTexImage"); n.location = (-500, y); n.image = bpy.data.images.load(os.path.join(tex, f"T_{pre}_{kind}.png"), check_existing=True); n.image.colorspace_settings.name = "sRGB" if color else "Non-Color"; return n
    nt.links.new(image("BaseColor", 300, True).outputs[0], b.inputs["Base Color"]); s = nt.nodes.new("ShaderNodeSeparateColor"); s.location = (-150, 0); nt.links.new(image("ORM", 0).outputs[0], s.inputs[0]); nt.links.new(s.outputs[1], b.inputs["Roughness"]); nt.links.new(s.outputs[2], b.inputs["Metallic"])
    n = nt.nodes.new("ShaderNodeNormalMap"); n.location = (-150, -300); n.uv_map = "UVMap"; nt.links.new(image("Normal", -300).outputs[0], n.inputs["Color"]); nt.links.new(n.outputs[0], b.inputs["Normal"]); return m


def build(W, tex, form):
    d = dict(np.load(os.path.join(W, "model.npz"))); v, F, uv, vn, src, side = A.whole(d, form); ob = stage.mesh(file(form), v, F); me = ob.data; assert len(me.polygons) == len(F) and len(me.vertices) == len(v), "faces were dropped"
    l = me.uv_layers.new(name="UVMap"); l.uv.foreach_set("vector", f32(uv).ravel()); me.normals_split_custom_set_from_vertices(vn.tolist()); me.materials.append(material(form, tex) if tex else stage.clay()); return ob, dict(v=v, F=F, src=src, side=side, part=d["vpart"][src], name=d["name"], vn=vn, cut=A.cuts(d))
