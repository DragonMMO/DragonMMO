"""The whole sheep in Blender: both halves as one mesh, with one material."""
import os
from common import *  # noqa: F403
import bmesh, bpy, stage
from bake import normals


def material(form, tex):
    pre = "Sheep" + ("" if form == "Ewe" else form); m = bpy.data.materials.new("M_" + pre); m.use_nodes = True; nt = m.node_tree; b = nt.nodes["Principled BSDF"]; b.location = (300, 0); b.inputs["Specular IOR Level"].default_value = .4
    def image(kind, y, color=False):
        n = nt.nodes.new("ShaderNodeTexImage"); n.location = (-500, y); n.image = bpy.data.images.load(os.path.join(tex, f"T_{pre}_{kind}.png"), check_existing=True); n.image.colorspace_settings.name = "sRGB" if color else "Non-Color"; return n
    nt.links.new(image("BaseColor", 300, True).outputs[0], b.inputs["Base Color"]); s = nt.nodes.new("ShaderNodeSeparateColor"); s.location = (-150, 0); nt.links.new(image("ORM", 0).outputs[0], s.inputs[0]); nt.links.new(s.outputs[1], b.inputs["Roughness"]); nt.links.new(s.outputs[2], b.inputs["Metallic"])
    n = nt.nodes.new("ShaderNodeNormalMap"); n.location = (-150, -300); n.uv_map = "UVMap"; nt.links.new(image("Normal", -300).outputs[0], n.inputs["Color"]); nt.links.new(n.outputs[0], b.inputs["Normal"]); return m


def whole(d, form):
    """Vertices, faces, UVs, normals, and for each vertex its twin on the left and its part."""
    v, F, uv = d[form].astype(float).copy(), d["f"].astype(int), d["uv"].reshape(-1, 4, 2); n = len(v); mid = np.r_[d["mid"], np.zeros(n - len(d["mid"]), bool)]; v[mid, 0] = 0; vn = normals(d, form); vn[mid, 0] = 0
    for i in np.flatnonzero(np.linalg.norm(vn, axis=1) < 1e-6): vn[i] = vn[F[(F == i).any(1)]].sum((0, 1))                 # in a sharp fold: as its neighbours
    vn[mid, 0] = 0; vn /= np.linalg.norm(vn, axis=1, keepdims=True)
    tw = np.arange(n); tw[~mid] = n + np.arange((~mid).sum()); src = np.r_[np.arange(n), np.flatnonzero(~mid)]; side = np.r_[np.ones(n), -np.ones((~mid).sum())]; m = np.stack([side, np.ones(len(side)), np.ones(len(side))], 1)
    return v[src] * m, np.vstack([F, tw[F][:, ::-1]]), np.vstack([uv, uv[:, ::-1]]).reshape(-1, 2), vn[src] * m, src, side


def cuts(d):
    """For each quad of the whole sheep, whether to cut it from corner 1 to 3. The same on every form: the way that folds least on the form it suits worst."""
    F = d["f"].astype(int); worst = np.ones((2, len(F)))
    for form in FORMS:
        q = d[form].astype(float)[F]
        for k in (0, 1): a, b, c, e = (q[:, (i + k) % 4] for i in range(4)); m, n = np.cross(b - a, c - a), np.cross(c - a, e - a); worst[k] = np.minimum(worst[k], (m * n).sum(1) / np.maximum(np.linalg.norm(m, axis=1) * np.linalg.norm(n, axis=1), 1e-15))
    k = worst[1] > worst[0]; return np.r_[k, ~k]                          # the right half counts its corners backwards


def triangles(ob, info):
    """A copy of the mesh for game files, cut into triangles."""
    me = ob.data.copy(); b = bmesh.new(); b.from_mesh(me); b.verts.ensure_lookup_table()
    for f, k in zip(list(b.faces), info["cut"]): v = [l.vert for l in f.loops]; bmesh.utils.face_split(f, v[int(k)], v[int(k) + 2])
    b.to_mesh(me); b.free(); me.normals_split_custom_set_from_vertices(info["vn"].tolist()); return me


def build(W, tex, form):
    d = dict(np.load(os.path.join(W, "model.npz"))); v, F, uv, vn, src, side = whole(d, form); name = "Sheep" + ("" if form == "Ewe" else form); ob = stage.mesh(name, v, F); me = ob.data; assert len(me.polygons) == len(F) and len(me.vertices) == len(v), "faces were dropped"
    l = me.uv_layers.new(name="UVMap"); l.uv.foreach_set("vector", f32(uv).ravel()); me.normals_split_custom_set_from_vertices(vn.tolist()); me.materials.append(material(form, tex) if tex else stage.clay()); return ob, dict(v=v, F=F, src=src, side=side, part=d["vpart"][src], name=d["name"], vn=vn, cut=cuts(d))
