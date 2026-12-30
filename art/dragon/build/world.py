"""Showcase environment: a grassy rock ledge over open country, late-afternoon sun."""
import bpy, math
import numpy as np
import openvdb
import stage
from detail import fbm, ss, mix
from mathutils import Vector


def link(m, a, b): m.node_tree.links.new(a, b)


def ramp(m, src, stops):
    r = m.node_tree.nodes.new("ShaderNodeValToRGB"); e = r.color_ramp.elements
    while len(e) < len(stops): e.new(.5)
    for q, (x, c) in zip(e, stops): q.position, q.color = x, (*c, 1)
    link(m, src, r.inputs[0]); return r.outputs[0]


def noise(m, vec, scale, detail=8, rough=.6, stretch=(1, 1, 1)):
    N = m.node_tree.nodes; mp = N.new("ShaderNodeMapping"); mp.inputs["Scale"].default_value = stretch; link(m, vec, mp.inputs[0])
    n = N.new("ShaderNodeTexNoise"); n.inputs["Scale"].default_value = scale; n.inputs["Detail"].default_value = detail; n.inputs["Roughness"].default_value = rough; link(m, mp.outputs[0], n.inputs["Vector"]); return n.outputs[0]


def ground_mat(name):
    """Earth and turf on the flats, weathered layered stone on the slopes."""
    m = bpy.data.materials.new(name); m.use_nodes = True; N = m.node_tree.nodes; b = N["Principled BSDF"]; b.inputs["Roughness"].default_value = .92
    g = N.new("ShaderNodeNewGeometry"); sp = N.new("ShaderNodeSeparateXYZ"); link(m, g.outputs["Normal"], sp.inputs[0]); P = N.new("ShaderNodeTexCoord").outputs["Object"]
    big, lay, fine = noise(m, P, .55), noise(m, P, 1.5, 12, .68, (.7, .7, 1.7)), noise(m, P, 9, 12, .72)
    rock = ramp(m, lay, ((.34, (.040, .036, .031)), (.47, (.118, .104, .086)), (.57, (.205, .182, .150)), (.70, (.33, .30, .255))))
    turf = ramp(m, big, ((.35, (.036, .050, .012)), (.52, (.075, .088, .020)), (.68, (.125, .115, .040))))
    ad = N.new("ShaderNodeMath"); ad.operation = "MULTIPLY_ADD"; ad.inputs[1].default_value = .30; link(m, fine, ad.inputs[0]); link(m, sp.outputs[2], ad.inputs[2])
    mr = N.new("ShaderNodeMapRange"); mr.inputs["From Min"].default_value = .90; mr.inputs["From Max"].default_value = 1.03; link(m, ad.outputs[0], mr.inputs[0])
    mx = N.new("ShaderNodeMix"); mx.data_type = "RGBA"; link(m, mr.outputs[0], mx.inputs[0]); pt = ramp(m, g.outputs["Pointiness"], ((.40, (.10, .09, .08)), (.49, (.85, .84, .82)), (.60, (1.35, 1.32, 1.25)))); ml = N.new("ShaderNodeMix"); ml.data_type = "RGBA"; ml.blend_type = "MULTIPLY"; ml.inputs[0].default_value = 1; link(m, rock, ml.inputs[6]); link(m, pt, ml.inputs[7]); link(m, ml.outputs[2], mx.inputs[6]); link(m, turf, mx.inputs[7]); link(m, mx.outputs[2], b.inputs["Base Color"])
    nrm = None
    for h, st, ds in ((lay, .9, .14), (fine, .9, .035)):
        bp = N.new("ShaderNodeBump"); bp.inputs["Strength"].default_value = st; bp.inputs["Distance"].default_value = ds; link(m, h, bp.inputs["Height"])
        if nrm: link(m, nrm, bp.inputs["Normal"])
        nrm = bp.outputs[0]
    link(m, nrm, b.inputs["Normal"]); return m


def rim(ang):
    """Distance from the middle of the ledge to its edge."""
    return 7.4 + 1.7 * np.cos(2 * (ang - 1.35)) + 1.5 * fbm(np.c_[np.cos(ang) * 1.5, np.sin(ang) * 1.5, np.zeros_like(ang)], 1.3, 4, .55, 7)


def top(x, y):
    p = np.c_[x, y, np.zeros_like(x)]; r = np.hypot(x, y - .8)
    return .045 * fbm(p, .55, 4, .5, 17) * ss(1.5, 4, np.hypot(x, (y - .4) * .7)) + .16 * fbm(p, .35, 3, .5, 19) * ss(3.0, 6.0, r)


def valley(x, y):
    p = np.c_[x, y, np.zeros_like(x)]; r = np.hypot(x, y)
    return -9.0 + .9 * fbm(p, .10, 4, .5, 13) + 2.6 * fbm(p, .022, 4, .5, 15) * ss(12, 60, r) + ss(90, 420, r) * (24 + 40 * fbm(p, .0065, 5, .5, 23))


def ledge(mat, h=.055):
    """The outcrop as a volume, so faces can overhang and break into beds and blocks."""
    lo, hi = np.array([-13.5, -13, -10.5]), np.array([13.5, 14, .8]); n = np.ceil((hi - lo) / h).astype(int)
    ax = [lo[i] + h * np.arange(n[i]) for i in range(3)]; X, Y = np.meshgrid(ax[0], ax[1], indexing="ij"); x, y = X.ravel(), Y.ravel()
    ang = np.arctan2(y - .8, x); r = np.hypot(x, y - .8); d0 = r - rim(ang); t = top(x, y); vol = np.empty(tuple(n), np.float32)
    band = np.flatnonzero((d0 > -2.6) & (d0 < 4.6))
    for k, z in enumerate(ax[2]):
        q = np.c_[x[band], y[band], np.full(len(band), z)]
        bed = z * .95 + 1.0 * fbm(q, .20, 4, .55, 51); c = bed - np.floor(bed); setback = -.11 * np.floor(bed) * .9        # each bed steps out a little further down
        blocks = .80 * fbm(q * [1, 1, .5], .40, 5, .55, 53) + .42 * fbm(q * [1, 1, .55], .9, 6, .6, 55) + .12 * fbm(q, 3.4, 5, .65, 57) + .42 * ss(.10, .0, np.abs(fbm(q * [1, 1, .22], .55, 3, .5, 59)))   # last term: upright cracks
        e = d0.copy(); e[band] = d0[band] - setback * 1.0 + blocks - .24 * ss(.0, .10, c) * ss(1, .80, c) + .10
        a, b = z - t, e; s = np.maximum(.22 - np.abs(a - b), 0) / .22; vol[:, :, k] = (np.maximum(a, b) + s * s * .22 * .25).reshape(n[0], n[1])
    vol = np.clip(vol, -4 * h, 4 * h); vol[0], vol[-1], vol[:, 0], vol[:, -1] = (4 * h,) * 4
    g = openvdb.FloatGrid(4 * h); g.copyFromArray(vol); v, f = g.convertToQuads()
    return stage.mesh("ledge", np.asarray(v) * h + lo, np.asarray(f), mat=mat)


def lowland(mat):
    n = 900; u = np.linspace(-1, 1, n); k = np.sign(u) * (np.abs(u) * 30 + 560 * np.abs(u) ** 5); X, Y = np.meshgrid(k, k, indexing="ij"); x, y = X.ravel(), Y.ravel()
    i = np.arange(n * n).reshape(n, n); f = np.stack([i[:-1, :-1], i[1:, :-1], i[1:, 1:], i[:-1, 1:]], -1).reshape(-1, 4)
    return stage.mesh("lowland", np.c_[x, y, valley(x, y)], f, mat=mat)


def leaf_mat(name, stops, trans=.38, rough=.55):
    m = bpy.data.materials.new(name); m.use_nodes = True; N = m.node_tree.nodes; b = N["Principled BSDF"]; b.inputs["Roughness"].default_value = rough
    c = ramp(m, N.new("ShaderNodeObjectInfo").outputs["Random"], stops); t = N.new("ShaderNodeBsdfTranslucent"); mx = N.new("ShaderNodeMixShader"); mx.inputs[0].default_value = trans
    link(m, c, b.inputs["Base Color"]); link(m, c, t.inputs[0]); link(m, b.outputs[0], mx.inputs[1]); link(m, t.outputs[0], mx.inputs[2]); link(m, mx.outputs[0], N["Material Output"].inputs[0]); return m


def clump(rng, mat, blades=26, spread=.10, ht=.13, heads=0):
    v, f = [], []
    for b in range(blades):
        a, r = rng.uniform(0, 6.28), spread * np.sqrt(rng.random()); o = np.array([r * np.cos(a), r * np.sin(a), -.01]); h = ht * rng.uniform(.5, 1.25) * (1.5 if b < heads else 1)
        d = rng.uniform(0, 6.28); lean = rng.uniform(.15, .75) * h * (.5 if b < heads else 1); D = np.array([np.cos(d), np.sin(d), 0]); w = np.array([-D[1], D[0], 0]) * rng.uniform(.0022, .0042) * (.5 if b < heads else 1); k = len(v)
        for t in (0, .45, .8): c = o + np.array([0, 0, h * t]) + D * lean * t * t; v += [c - w * (1 - t * .6), c + w * (1 - t * .6)]
        e = o + np.array([0, 0, h * .97]) + D * lean; v.append(e); f += [(k, k + 1, k + 3, k + 2), (k + 2, k + 3, k + 5, k + 4), (k + 4, k + 5, k + 6)]
        if b < heads:                                            # seed head
            k = len(v); s = .0055; v += [e + np.array(q) * s for q in ((1, 0, -2.5), (0, 1, -2.5), (-1, 0, -2.5), (0, -1, -2.5), (0, 0, 2.5))]; f += [(k, k + 1, k + 4), (k + 1, k + 2, k + 4), (k + 2, k + 3, k + 4), (k + 3, k, k + 4)]
    return stage.mesh("clump", v, f, mat=mat)


def haze(m, col=(.62, .72, .84), near=25, dist=330):
    """Aerial perspective by camera distance, inside the material so edges and lens blur stay clean."""
    N = m.node_tree.nodes; out = N["Material Output"]; src = out.inputs[0].links[0].from_socket; cd = N.new("ShaderNodeCameraData"); lp = N.new("ShaderNodeLightPath"); prev = cd.outputs["View Distance"]
    for op, val in (("SUBTRACT", near), ("MAXIMUM", 0), ("DIVIDE", -dist)): q = N.new("ShaderNodeMath"); q.operation = op; q.inputs[1].default_value = val; link(m, prev, q.inputs[0]); prev = q.outputs[0]
    ex = N.new("ShaderNodeMath"); ex.operation = "EXPONENT"; link(m, prev, ex.inputs[0]); iv = N.new("ShaderNodeMath"); iv.operation = "SUBTRACT"; iv.inputs[0].default_value = 1; link(m, ex.outputs[0], iv.inputs[1])
    g = N.new("ShaderNodeMath"); g.operation = "MULTIPLY"; link(m, iv.outputs[0], g.inputs[0]); link(m, lp.outputs["Is Camera Ray"], g.inputs[1])
    em = N.new("ShaderNodeEmission"); em.inputs[0].default_value = (*col, 1); mx = N.new("ShaderNodeMixShader"); link(m, g.outputs[0], mx.inputs[0]); link(m, src, mx.inputs[1]); link(m, em.outputs[0], mx.inputs[2]); link(m, mx.outputs[0], out.inputs[0])


def scatter(name, pts, scale, child, rng):
    """Instances of child on tiny faces: one per point, random heading."""
    a = rng.uniform(0, 6.28, len(pts)); s = scale * .5; c, d = np.cos(a), np.sin(a); Q = []
    for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1)): Q.append(np.c_[pts[:, 0] + (x * c - y * d) * s, pts[:, 1] + (x * d + y * c) * s, pts[:, 2]])
    ob = stage.mesh(name, np.stack(Q, 1).reshape(-1, 3), np.arange(len(pts) * 4).reshape(-1, 4), smooth=False)
    child.parent = ob; ob.instance_type = "FACES"; ob.use_instance_faces_scale = True; ob.show_instancer_for_render = False
    return ob


def tree(rng, leaf, bark):
    """Broadleaf: clustered crown of small leaf cards around a branching trunk."""
    P = []
    for k in range(15):
        a, r = rng.uniform(0, 6.28), 2.6 * np.sqrt(rng.random()); P.append((np.array([r * np.cos(a), r * np.sin(a), rng.uniform(3.4, 8.2) - r * .55]), rng.uniform(.75, 1.45)))
    v, f, o = [], [], 0
    for c, r in P:
        n = int(2600 * r); d = rng.normal(size=(n, 3)); d[:, 2] *= .8; d /= np.linalg.norm(d, axis=1, keepdims=True); q = c + d * r * (rng.random((n, 1)) ** .4) * rng.uniform(.85, 1.12, (n, 1))
        t = rng.normal(size=(n, 3)); t /= np.linalg.norm(t, axis=1, keepdims=True); u = np.cross(t, d + rng.normal(size=(n, 3)) * .5); u /= np.linalg.norm(u, axis=1, keepdims=True); s = .062
        v.append(np.stack([q - t * s, q - u * s * .55, q + t * s, q + u * s * .55], 1).reshape(-1, 3)); f.append(np.arange(n * 4).reshape(-1, 4) + o); o += n * 4
    nl = o // 4; th = np.linspace(0, 6.283, 9)[:-1]
    def limb(a, b, ra, rb):
        nonlocal o
        a, b = np.array(a, float), np.array(b, float); z = (b - a) / np.linalg.norm(b - a); x = np.cross(z, [.3, 1, .2]); x /= np.linalg.norm(x); y = np.cross(z, x)
        for c, r in ((a, ra), (b, rb)): v.append(c + (x[None] * np.cos(th)[:, None] + y[None] * np.sin(th)[:, None]) * r)
        f.append(np.array([(j, (j + 1) % 8, 8 + (j + 1) % 8, 8 + j) for j in range(8)]) + o); o += 16
    limb((0, 0, -.6), (.1, 0, 3.0), .30, .20)
    for c, r in P: limb((.1, 0, rng.uniform(2.0, 3.0)), c, .13, .03)
    ob = stage.mesh("tree", np.vstack(v), np.vstack(f), smooth=False); ob.data.materials.append(leaf); ob.data.materials.append(bark)
    mi = np.zeros(len(ob.data.polygons), np.int32); mi[nl:] = 1; ob.data.polygons.foreach_set("material_index", mi); return ob


def boulder(rng, mat, seed):
    n = 48; u = np.linspace(-1, 1, n); g = np.stack(np.meshgrid(u, u, u, indexing="ij"), -1).reshape(-1, 3) * 1.5; e = rng.normal(size=(9, 3)); e /= np.linalg.norm(e, axis=1, keepdims=True)
    d = np.maximum(np.linalg.norm(g * [1, 1.2, 1.5], axis=1) - 1, (g @ e.T - rng.uniform(.55, .85, 9)).max(1)) + .16 * fbm(g, 1.6, 5, .55, seed)
    q = openvdb.FloatGrid(1.0); q.copyFromArray(d.reshape(n, n, n).astype(np.float32)); v, f = q.convertToQuads(); return stage.mesh("boulder", (np.asarray(v) / (n - 1) * 2 - 1) * 1.5, np.asarray(f), mat=mat)


def build(sun=(38, 148), ground=True, energy=4.6, sky=.115, seeds=True):
    """sun = (elevation, compass angle) in degrees."""
    rng = np.random.default_rng(4); sc = bpy.context.scene; gm = ground_mat("ground"); lowland(gm)
    if ground:
        ledge(gm)
        green = leaf_mat("grass", ((0, (.050, .085, .014)), (.55, (.100, .135, .026)), (1, (.215, .190, .060)))); dry = leaf_mat("dry grass", ((0, (.24, .19, .085)), (1, (.38, .31, .15))))
        n = 260000; p = np.c_[rng.uniform(-10.5, 10.5, n), rng.uniform(-10.5, 11.5, n)]; x, y = p.T; in_ = rim(np.arctan2(y - .8, x)) - np.hypot(x, y - .8)
        patch = fbm(np.c_[p, x * 0], .45, 4, .55, 41); ok = (in_ > .10 + .5 * np.maximum(patch, 0)) & (rng.random(n) < .55 + 1.1 * patch); P = np.c_[p, top(x, y) - .012][ok]; sz = (.75 + .9 * np.clip(patch[ok] + .15, -.35, .8)) * rng.uniform(.7, 1.3, len(P))
        kind = rng.choice(4, len(P), p=(.32, .32, .31, .05)); kids = [clump(rng, green), clump(rng, green, 30, .11, .11), clump(rng, green, 20, .08, .17), clump(rng, dry, 11, .06, .22, 7)]
        if not seeds: kids.pop().hide_render = True
        for k in range(len(kids)): scatter(f"grass{k}", P[kind == k], sz[kind == k], kids[k], rng)
        # loose stones, kept clear of the feet
        n = 70; a, r = rng.uniform(0, 6.28, n), rng.uniform(2.9, 8.2, n); x, y = r * np.cos(a), r * np.sin(a) + .4; ok = (rim(np.arctan2(y - .8, x)) - np.hypot(x, y - .8) > .3); s = .07 + .30 * rng.random(n) ** 3.5; Q = np.c_[x, y, top(x, y) + s * .15][ok]; k3 = rng.integers(0, 3, len(Q))
        for k in range(3): scatter(f"stones{k}", Q[k3 == k], s[ok][k3 == k], boulder(rng, gm, 60 + k), rng)
    leaf = leaf_mat("leaf", ((0, (.024, .052, .012)), (.6, (.048, .086, .018)), (1, (.105, .112, .028)))); bark = stage.clay("bark", (.07, .052, .036), .9)
    n = 2600; r = 400 * np.sqrt(rng.random(n)); a = rng.uniform(0, 6.283, n); p = np.c_[r * np.cos(a), r * np.sin(a)]; ok = (fbm(np.c_[p, r * 0], .02, 3, .5, 43) > -.02) & (r > 46); P = np.c_[p, valley(*p.T)][ok]
    part = rng.integers(0, 3, len(P))
    for k in range(3): scatter(f"trees{k}", P[part == k], rng.uniform(.8, 1.6, (part == k).sum()), tree(rng, leaf, bark), rng)
    for m in (gm, leaf, bark): haze(m)
    w = bpy.data.worlds.new("sky"); sc.world = w; w.use_nodes = True; nt = w.node_tree; bg = nt.nodes["Background"]; sk = nt.nodes.new("ShaderNodeTexSky")
    types = [t.identifier for t in sk.bl_rna.properties["sky_type"].enum_items]; sk.sky_type = "MULTIPLE_SCATTERING" if "MULTIPLE_SCATTERING" in types else types[-1]
    sk.sun_elevation, sk.sun_rotation = math.radians(sun[0]), math.radians(sun[1]); sk.sun_disc = False; bg.inputs[1].default_value = sky
    for k, val in (("aerosol_density", 1.6), ("altitude", 300)):
        if hasattr(sk, k): setattr(sk, k, val)
    # soft broken cloud, seen mostly near the horizon
    N = nt.nodes; L = nt.links.new; tc = N.new("ShaderNodeTexCoord"); mp = N.new("ShaderNodeMapping"); mp.inputs["Scale"].default_value = (1, 1, 3.2); mp.inputs["Location"].default_value = (3.1, .4, 0); L(tc.outputs["Generated"], mp.inputs[0]); nz = N.new("ShaderNodeTexNoise"); nz.inputs["Scale"].default_value = 2.3; nz.inputs["Detail"].default_value = 9; nz.inputs["Roughness"].default_value = .56; nz.inputs["Distortion"].default_value = .25; L(mp.outputs[0], nz.inputs["Vector"])
    mr = N.new("ShaderNodeMapRange"); mr.inputs["From Min"].default_value = .50; mr.inputs["From Max"].default_value = .74; mr.inputs["To Max"].default_value = .75; mr.interpolation_type = "SMOOTHSTEP"; L(nz.outputs[0], mr.inputs[0])
    mx = N.new("ShaderNodeMix"); mx.data_type = "RGBA"; L(mr.outputs[0], mx.inputs[0]); L(sk.outputs[0], mx.inputs[6]); mx.inputs[7].default_value = (7.2, 6.7, 6.1, 1); L(mx.outputs[2], bg.inputs[0])
    d = bpy.data.lights.new("sun", "SUN"); d.energy = energy; d.angle = math.radians(.6); d.color = (1, .89, .72); o = bpy.data.objects.new("sun", d); sc.collection.objects.link(o)
    el, az = math.radians(sun[0]), math.radians(sun[1]); v = Vector((math.sin(az) * math.cos(el), math.cos(az) * math.cos(el), math.sin(el))); o.rotation_euler = v.to_track_quat("Z", "Y").to_euler()
    sc.view_settings.look = "AgX - Medium High Contrast"
