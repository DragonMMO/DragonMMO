"""Builds the full dragon in Blender from model.npz: mirrored meshes, UVs, materials."""
import os
import bpy
import numpy as np
import stage, parts, shape, baby
from field import unit
from retopo_util import mirrored

MX = np.array([-1, 1, 1], np.float32)
SETS = ("Body", "Head", "Wing", "Hard", "Eye")
UPPER, LOWER = 12, 5                                             # degrees that the hatchling's lids close


def material(name, tex, trans=False, simple=None, form=None):
    pre = "Dragon" + (shape.FORM if form is None else form)
    m = bpy.data.materials.new(f"M_{pre}_" + name); m.use_nodes = True
    nt = m.node_tree; b = nt.nodes["Principled BSDF"]; b.location = (300, 0)
    def image(kind, y, data=True):
        p = os.path.join(tex, f"T_{pre}_{name}_{kind}.png")
        if not os.path.exists(p): return None
        n = nt.nodes.new("ShaderNodeTexImage"); n.location = (-500, y); n.image = bpy.data.images.load(p, check_existing=True)
        n.image.colorspace_settings.name = "Non-Color" if data else "sRGB"
        return n
    base = image("BaseColor", 300, False)
    if base: nt.links.new(base.outputs[0], b.inputs["Base Color"])
    orm = image("ORM", 0)
    if orm:
        s = nt.nodes.new("ShaderNodeSeparateColor"); s.location = (-150, 0)
        nt.links.new(orm.outputs[0], s.inputs[0]); nt.links.new(s.outputs[1], b.inputs["Roughness"]); nt.links.new(s.outputs[2], b.inputs["Metallic"])
    nm = image("Normal", -300)
    if nm:
        n = nt.nodes.new("ShaderNodeNormalMap"); n.location = (-150, -300); n.uv_map = "UVMap"
        nt.links.new(nm.outputs[0], n.inputs["Color"]); nt.links.new(n.outputs[0], b.inputs["Normal"])
    if name in ("Body", "Head"):
        b.inputs["Specular IOR Level"].default_value = .45
        b.inputs["Subsurface Weight"].default_value = .06 if name == "Head" else .03
        b.inputs["Subsurface Radius"].default_value = (.02, .008, .005)
    if name == "Eye":
        b.inputs["Roughness"].default_value = .06; b.inputs["Coat Weight"].default_value = 1.0; b.inputs["Coat Roughness"].default_value = .02
        b.inputs["Emission Color"].default_value = (0, 0, 0, 1)
    if trans and base:                                                   # light glows through the wing skin
        t = image("Transmission", -600)
        tr = nt.nodes.new("ShaderNodeBsdfTranslucent"); tr.location = (300, -420)
        g = nt.nodes.new("ShaderNodeGamma"); g.location = (0, 420); g.inputs[1].default_value = .55
        mx = nt.nodes.new("ShaderNodeMixShader"); mx.location = (600, 0)
        k = nt.nodes.new("ShaderNodeMath"); k.operation = "MULTIPLY"; k.inputs[1].default_value = .62; k.location = (300, 260)
        out = nt.nodes["Material Output"]; out.location = (820, 0)
        nt.links.new(base.outputs[0], g.inputs[0]); nt.links.new(g.outputs[0], tr.inputs[0]); nt.links.new(t.outputs[0], k.inputs[0])
        nt.links.new(k.outputs[0], mx.inputs[0]); nt.links.new(b.outputs[0], mx.inputs[1]); nt.links.new(tr.outputs[0], mx.inputs[2]); nt.links.new(mx.outputs[0], out.inputs[0])
        if nm: nt.links.new(n.outputs[0], tr.inputs["Normal"])
    return m


def obj(name, v, F, uv, mats, midx=None):
    ob = stage.mesh(name, v, F); me = ob.data
    assert len(me.polygons) == len(F), name
    l = me.uv_layers.new(name="UVMap"); l.uv.foreach_set("vector", np.asarray(uv, np.float32).ravel())
    for m in mats: me.materials.append(m)
    if midx is not None: me.polygons.foreach_set("material_index", np.asarray(midx, np.int32))
    me.update()
    return ob


def eyelid(v):
    """Lower the upper lid, more towards the nose, for a hard stare; the female looks softer. Left half only."""
    e = shape.head_pt(shape.EYE_C); R = np.linalg.norm(shape.head_pt(shape.EYE_C + np.array([0, shape.EYE_R, 0])) - e); M = shape.head_matrix()[0]
    d = unit(M @ shape.EYE_DIR); f = M @ np.array([0, 1., 0]); f = unit(f - d * (f @ d)); u = np.cross(d, f); u = u if u[2] > 0 else -u
    r = v - e; a, b, c = r @ f / R, r @ u / R, r @ d / R; s = lambda x0, x1, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - x0) / (x1 - x0), 0, 1))
    w = s(2.3, .85, np.hypot(a, b)) * s(-.25, .55, b + .25 * a) * (c > -.35)
    q = r - shape.STARE * w[:, None] * R * (.40 + .16 * np.clip(a, -1, 1))[:, None] * u + w[:, None] * R * .10 * d
    n = np.linalg.norm(q, axis=1); k = np.where((w > .08) & (n < 1.07 * R), 1.07 * R / n, 1); return e + q * k[:, None]


def soft_lids(v):
    """The hatchling's lids: both turn over the ball about the line from corner to corner, so they never cut into it. The upper one comes down over the top of the pupil. Left half only."""
    e = shape.head_pt(shape.EYE_C); R = shape.EYE_R * shape.HEAD_S; M = shape.head_matrix()[0] / shape.HEAD_S; d = M @ shape.EYE_DIR; f, u = (M @ x for x in baby.eye_axes(shape.EYE_DIR, shape.LID[0]))
    r = (v - e) / R; a, b, c = r @ f, r @ u, r @ d; s = lambda x0, x1, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - x0) / (x1 - x0), 0, 1)); n = np.linalg.norm(r, axis=1)
    t = np.degrees(np.arctan2(b, c)); near = s(1.55, 1.1, n) * s(-.5, 0, c + .5 * (b > 0)); up, lo = near * s(0, 52, t) * s(105, 54, t), near * s(0, -46, t) * s(-105, -50, t)
    t = np.radians(t - up * (UPPER + 1.5 * np.clip(a, -1, 1)) + lo * LOWER)
    hug = np.where((n > 1.02) & (n < 1.55), (1.02 + (n - 1.02) * (.35 + .65 * s(1.1, 1.55, n))) / np.maximum(n, .1), 1); hug = 1 + (hug - 1) * s(-.4, .1, c); k = np.hypot(b, c) * hug * (1 + .05 * up)   # and lie close to it, also in the corners
    q = e + R * (np.outer(a * hug, f) + np.outer(k * np.sin(t), u) + np.outer(k * np.cos(t), d)); return np.where((up + lo + np.abs(hug - 1) > 0)[:, None], q, v)   # the rest stays exactly where it is, or the halves would not join


def sink_horns(v, F, fid, t, names, depth=.045):
    """Push the open base ring of every horn into the skull so no rim shows."""
    v = v.copy(); C = F.ravel(); t = t[:, 1]; part = np.repeat(fid, F.shape[1])
    for j, n in enumerate(names):
        if not n.startswith("horn"): continue
        m = part == j; lv = np.unique(np.round(t[m], 5)); base, up = np.unique(C[m & (np.abs(t - lv[0]) < 1e-4)]), np.unique(C[m & (np.abs(t - lv[1]) < 1e-4)])
        ax = v[base].mean(0) - v[up].mean(0); v[base] += ax / np.linalg.norm(ax) * depth
    return v


def flip(F, uv):
    return F[:, ::-1], uv.reshape(len(F), 4, 2)[:, ::-1].reshape(-1, 2)


def build(W, tex):
    d = np.load(os.path.join(W, "model.npz"))
    M = {n: material(n, tex, n == "Wing") for n in SETS}
    # skin: one closed surface, two texture sets
    v = (soft_lids if shape.FORM == "Baby" else eyelid)(d["v"].astype(float)); F = np.vstack([d["body_f"], d["head_f"]]); uv = np.vstack([d["body_uv"], d["head_uv"]])
    mi = np.r_[np.zeros(len(d["body_f"]), int), np.ones(len(d["head_f"]), int)]
    vf, Ff, mir = mirrored(v, F); uvr = flip(F, uv)[1]
    skin = obj("Dragon_Skin", vf, Ff, np.vstack([uv, uvr]), [M["Body"], M["Head"]], np.r_[mi, mi])
    tongue = obj("Dragon_Tongue", d["tongue_v"], d["tongue_f"], d["tongue_uv"], [M["Head"]])
    # wings
    wv, wf, wu = d["wing_v"], d["wing_f"], d["wing_uv"]; fr, ur = flip(wf, wu)
    wing = obj("Dragon_Wings", np.vstack([wv, wv * MX]), np.vstack([wf, fr + len(wv)]), np.vstack([wu, ur]), [M["Wing"]])
    # hard parts: paired ones are mirrored, centre ones are not
    hv, hf, hu, hid = d["hard_v"], d["hard_f"], d["hard_uv"], d["hard_id"]; names = [str(n) for n in d["hard_name"]]; hv = sink_horns(hv, hf, hid, d["hard_t"], names, .02 if shape.FORM == "Baby" else .045)
    pair = np.array([n.endswith(".L") for n in names]); vid = np.zeros(len(hv), int); vid[hf.ravel()] = np.repeat(hid, 4)
    pf = pair[hid]; f2, u2 = flip(hf[pf], hu.reshape(-1, 4, 2)[pf].reshape(-1, 2))
    hard = obj("Dragon_Hard", np.vstack([hv, hv * MX]), np.vstack([hf, f2 + len(hv)]), np.vstack([hu, u2]), [M["Hard"]])
    keep = np.r_[np.ones(len(hv), bool), pair[vid]]
    info = dict(names=names, vid=np.r_[vid, vid], side=np.r_[np.zeros(len(hv), int), np.ones(len(hv), int)], bones=[str(b) for b in d["hard_bone"]], keep=keep)
    # eyes
    eyes = []
    for sd, n in ((1, "L"), (-1, "R")):
        e = parts.eye(sd, 32, 16); ob = stage.mesh("Dragon_Eye_" + n, e["v"], e["f"], mat=M["Eye"]); me = ob.data
        l = me.uv_layers.new(name="UVMap"); vi = np.empty(len(me.loops), np.int32); me.loops.foreach_get("vertex_index", vi)
        l.uv.foreach_set("vector", e["uvv"][vi].astype(np.float32).ravel()); eyes.append(ob)
    return dict(skin=skin, tongue=tongue, wing=wing, hard=hard, eyes=eyes, hard_info=info, mats=M, nwing=len(wv), mirror=mir)
