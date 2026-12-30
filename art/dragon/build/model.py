"""Stage 2: UV charts and the assembled low-poly model. blender -b -P model.py -- workdir
Everything is authored as the left half; the right half mirrors it and shares its texture space."""
import sys, os, time
sys.path.insert(0, os.path.dirname(__file__))
import bpy
import numpy as np
import stage, shape, regions, parts, wings

W = sys.argv[sys.argv.index("--") + 1] if "--" in sys.argv else ""
t0 = time.time()
log = lambda *a: print(f"[{time.time() - t0:5.1f}s]", *a, flush=True)


def adjacency(F):
    e = np.sort(np.stack([F, np.roll(F, -1, 1)], 2).reshape(-1, 2), 1)
    _, inv, cnt = np.unique(e, axis=0, return_inverse=True, return_counts=True)
    inv = inv.ravel(); order = np.argsort(inv, kind="stable"); s = inv[order]
    nb = np.full(F.size, -1)
    same = np.flatnonzero(s[1:] == s[:-1])
    a, b = order[same], order[same + 1]
    nb[a], nb[b] = b // F.shape[1], a // F.shape[1]
    return nb.reshape(F.shape)


def smooth_labels(lab, nb, it=10, small=60):
    k = lab.max() + 1
    for _ in range(it):
        v = np.zeros((len(lab), k)); v[np.arange(len(lab)), lab] += 1.6
        for j in range(nb.shape[1]):
            m = nb[:, j] >= 0
            v[np.flatnonzero(m), lab[nb[m, j]]] += 1
        lab = v.argmax(1)
    while True:                                                 # absorb islands too small to be worth a chart
        comp = np.full(len(lab), -1); c = 0; sizes = []
        for i in range(len(lab)):
            if comp[i] >= 0: continue
            st = [i]; comp[i] = c; n = 0
            while st:
                x = st.pop(); n += 1
                for y in nb[x]:
                    if y >= 0 and comp[y] < 0 and lab[y] == lab[x]: comp[y] = c; st.append(y)
            sizes.append(n); c += 1
        sizes = np.array(sizes); bad = np.flatnonzero(sizes < np.where(lab[np.unique(comp, return_index=True)[1]] > 16, 6, small))
        if not len(bad): return lab, comp
        b = bad[sizes[bad].argmin()]; idx = np.flatnonzero(comp == b)
        out = nb[idx]; out = out[(out >= 0)]; out = out[comp[out] != b]
        if not len(out): return lab, comp
        lab[idx] = np.bincount(lab[out]).argmax()


def body_labels(S, v, F):
    c = v[F].mean(1); n = S.grad(c); n /= np.linalg.norm(n, axis=1, keepdims=True)
    part = regions.region_dist(S, c).argmin(1)
    i, ang, s = regions.trunk_coords(c)
    lab = np.zeros(len(F), int)
    lab[part == 0] = np.where(i < 5.7, 0, np.where(i < 12.9, 1, 2))[part == 0]
    for p, base, foot in ((1, 3, shape.ARM["wrist"][2] - .13), (2, 7, .32)):
        m = part == p
        low = c[:, 2] < foot
        lab[m & ~low] = base + (n[:, 0] < 0)[m & ~low]
        lab[m & low] = base + 2 + (n[:, 2] < -.15)[m & low]
    m = part == 3; lab[m] = 11 + (n[:, 2] < 0)[m]
    head = part >= 4
    lab[head] = 13
    h = shape.head_inv(c); q = shape.jaw_open(h, -shape.JAW_OPEN)
    lab[head & (part == 5) & (q[:, 1] > .13)] = 16
    lab[head & (np.linalg.norm(np.abs(h) * [1, 1, 1] - shape.EYE_C, axis=1) < shape.EYE_R * 1.10)] = 17
    mm = regions.mouth_mask(c, n, part) > .5
    lab[head & mm & (part == 4)] = 14
    lab[head & mm & (part == 5)] = 15
    return lab, part


def unwrap(ob, seams_from=None, it=60, method="MINIMUM_STRETCH"):
    """SLIM unwrap with seams between labels."""
    me = ob.data
    assert seams_from is None or len(me.polygons) == len(seams_from), f"{ob.name}: degenerate faces were dropped"
    if seams_from is not None:
        F = np.empty(len(me.loops), np.int32); me.loops.foreach_get("edge_index", F)
        n = len(me.loops) // len(me.polygons)
        lo = np.full(len(me.edges), 1 << 30); hi = np.full(len(me.edges), -1)
        L = np.repeat(seams_from, n)
        np.minimum.at(lo, F, L); np.maximum.at(hi, F, L)
        me.edges.foreach_set("use_seam", lo != hi)
    me.uv_layers.new(name="UVMap")
    bpy.context.view_layer.objects.active = ob
    bpy.ops.object.select_all(action="DESELECT"); ob.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT"); bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.unwrap(method=method, iterations=it, fill_holes=True, margin=.002)
    bpy.ops.uv.average_islands_scale()
    bpy.ops.object.mode_set(mode="OBJECT")


def pack(obs, margin=.0025, shape_method="CONCAVE", rot="ANY"):
    bpy.ops.object.select_all(action="DESELECT")
    for o in obs: o.select_set(True)
    bpy.context.view_layer.objects.active = obs[0]
    bpy.ops.object.mode_set(mode="EDIT"); bpy.ops.mesh.select_all(action="SELECT"); bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.pack_islands(rotate=True, rotate_method=rot, scale=True, margin_method="FRACTION", margin=margin, shape_method=shape_method)
    bpy.ops.object.mode_set(mode="OBJECT")


def uv_of(ob):
    a = np.empty(len(ob.data.loops) * 2, np.float32); ob.data.uv_layers["UVMap"].uv.foreach_get("vector", a)
    return a.reshape(-1, 2)


def set_uv(ob, uv):
    l = ob.data.uv_layers.get("UVMap") or ob.data.uv_layers.new(name="UVMap")
    l.uv.foreach_set("vector", np.asarray(uv, np.float32).ravel())


def stats(name, v, F, uv):
    """Coverage of the texture and how even the texel density is."""
    q = uv.reshape(len(F), -1, 2)
    a2 = .5 * np.abs((q[:, 1, 0] - q[:, 0, 0]) * (q[:, 2, 1] - q[:, 0, 1]) - (q[:, 2, 0] - q[:, 0, 0]) * (q[:, 1, 1] - q[:, 0, 1]))
    a3 = .5 * np.linalg.norm(np.cross(v[F[:, 1]] - v[F[:, 0]], v[F[:, 2]] - v[F[:, 0]]), axis=1)
    s = np.sqrt(a2 / np.maximum(a3, 1e-12)); s /= np.median(s)
    log(f"{name}: faces {len(F)}, texture used {2 * a2.sum():.0%}, density spread p2 {np.percentile(s, 2):.2f} p98 {np.percentile(s, 98):.2f}")


def wing_hand(S, v, F):
    """The remesher rounds off the wing thumb and flattens the knuckles: stretch them back onto the sculpt."""
    ww = shape.WING["wrist"]; o = ww + np.array([0, -.02, .02]); tip = ww + np.array([.13, -.26, .045]); L = np.linalg.norm(tip - o); ax = (tip - o) / L
    v = v.astype(float).copy()
    def stretch():
        r = v - o; s = r @ ax; rad = np.linalg.norm(r - s[:, None] * ax, axis=1)
        m = (np.linalg.norm(v - ww, axis=1) < .36) & (rad < .085) & (s > .07); assert m.sum() >= 12, "this remesh lost the wing thumb: use the stored retopo.npz or roll again"; top = s[m].max()
        v[m] += (.07 + (s - .07) * (L + .024 - .07) / (top - .07) - s)[m, None] * ax; return L + .024 - top
    short = stretch()
    near = np.flatnonzero(np.linalg.norm(v - ww, axis=1) < .34); e = np.unique(np.sort(np.stack([F, np.roll(F, -1, 1)], 2).reshape(-1, 2), 1), axis=0); deg = np.bincount(e.ravel(), minlength=len(v))[:, None]
    for i in range(12):
        if i in (5, 9): stretch()
        a = np.zeros_like(v); np.add.at(a, e[:, 0], v[e[:, 1]]); np.add.at(a, e[:, 1], v[e[:, 0]]); d = (a / np.maximum(deg, 1) - v)[near]
        n = S.grad(v[near]); n /= np.linalg.norm(n, axis=1, keepdims=True); v[near] += .35 * (d - n * (d * n).sum(1, keepdims=True)); v[near] = S.project(v[near], 2)[0]
    stretch(); v[near] = S.project(v[near], 2)[0]
    print(f"wing thumb restored: tip was {short * 100:.1f} cm short, nearest vertex now {np.linalg.norm(v[near] - tip, axis=1).min() * 100:.1f} cm from it; {len(near)} vertices refitted")
    return v


if __name__ == "__main__":
    stage.reset()
    S = shape.build()
    d = np.load(os.path.join(W, "low_body.npz"))
    nh, fh = int(d["nh"]), int(d["fh"])
    v, F = d["v"][:nh], d["f"][:fh]; v = wing_hand(S, v, F)
    lab, part = body_labels(S, v, F)
    lab, comp = smooth_labels(lab, adjacency(F))
    log("charts", len(np.unique(comp)), "labels", np.bincount(lab))
    out = {}
    head = lab >= 13
    obs = {}
    for name, m in (("body", ~head), ("head", head)):
        f = F[m]; used = np.unique(f); re = np.full(len(v), -1); re[used] = np.arange(len(used))
        ob = stage.mesh(name, v[used], re[f]); unwrap(ob, comp[m], 220); obs[name] = (ob, used, f, np.flatnonzero(m))
        log("unwrapped", name)
    # mouth charts are mostly hidden: give the outside of the head more texels
    ho = obs["head"][0]; uv = uv_of(ho); mm = np.repeat(np.isin(lab[head], (14, 15, 17, 18)), 4)
    uv[mm] *= .62; set_uv(ho, uv)
    # tongue shares the head texture
    tg = parts.tongue(); to = stage.mesh("tongue", tg["v"], tg["f"])
    L = np.linalg.norm(tg["v"][-1] - tg["v"][0]); k = np.sqrt((lambda q: .5 * np.abs((q[:, 1, 0] - q[:, 0, 0]) * (q[:, 2, 1] - q[:, 0, 1]) - (q[:, 2, 0] - q[:, 0, 0]) * (q[:, 1, 1] - q[:, 0, 1])).sum())(uv.reshape(-1, 4, 2)))
    a3 = .5 * np.linalg.norm(np.cross(v[F[head][:, 1]] - v[F[head][:, 0]], v[F[head][:, 2]] - v[F[head][:, 0]]), axis=1).sum()
    k = k / np.sqrt(a3)
    set_uv(to, (tg["uv"].reshape(-1, 2) * [.30, L] * k * .7))
    pack([obs["body"][0]]); pack([ho, to])
    # wing sheet
    w = wings.build(); wo = stage.mesh("wing", w["v"], w["f"]); unwrap(wo, w["side"]); pack([wo], .003, "CONVEX")
    log("wing unwrapped")
    # hard parts: lofts keep their (around, along) layout, scaled to real size
    P = [p for p in parts.all_parts() if not p[0].endswith(".R")]
    for n, rows, i in wings.tip_claws(): P.append((n + ".L", parts.loft(rows, 6, 4), n, "claw"))
    hv, hf, huv, hid, ht, off = [], [], [], [], [], 0
    for j, (n, p, bone, mat) in enumerate(P):
        rg = p["v"].reshape(p["rings"] + 1, p["seg"], 3)
        ln = np.linalg.norm(np.diff(rg.mean(1), axis=0), axis=1).sum()
        ci = np.linalg.norm(rg - np.roll(rg, 1, 1), axis=2).sum(1)
        big = 1.8 if mat == "tooth" else 1.35 if n.startswith(("horn", "brow", "nose", "jaw", "chin")) else 1.0
        cw = np.percentile(ci, 75) * big
        t = p["uv"][..., 1]; u = p["uv"][..., 0]
        wd = np.interp(t, np.linspace(0, 1, len(ci)), np.maximum(ci / ci.max(), .12))
        huv.append(np.stack([(u - .5) * wd * cw / np.percentile(ci / ci.max(), 75) + j * 3, t * ln * big], -1).reshape(-1, 2))
        hv.append(p["v"]); hf.append(p["f"] + off); off += len(p["v"])
        hid.append(np.full(len(p["f"]), j)); ht.append(p["uv"].reshape(-1, 2))
    hv, hf, huv, hid, ht = np.vstack(hv), np.vstack(hf), np.vstack(huv), np.concatenate(hid), np.vstack(ht)
    po = stage.mesh("hard", hv, hf); set_uv(po, huv); pack([po], .002, "AABB", "AXIS_ALIGNED")
    log("hard parts packed", len(P))
    for name in ("body", "head"):
        ob, used, f, fi = obs[name]; stats(name, v, f, uv_of(ob))
        out[name + "_f"], out[name + "_uv"], out[name + "_lab"] = f, uv_of(ob), lab[fi]
    stats("wing", w["v"], w["f"], uv_of(wo)); stats("hard", hv, hf, uv_of(po))
    np.savez(os.path.join(W, "model.npz"), v=v, **out, tongue_v=tg["v"], tongue_f=tg["f"], tongue_uv=uv_of(to), tongue_t=tg["uv"].reshape(-1, 2),
             wing_v=w["v"], wing_f=w["f"], wing_uv=uv_of(wo), wing_side=w["side"], hard_v=hv, hard_f=hf, hard_uv=uv_of(po), hard_id=hid, hard_t=ht,
             hard_name=np.array([p[0] for p in P]), hard_mat=np.array([p[3] for p in P]), hard_bone=np.array([str(p[2]) for p in P]))
    log("saved")
    # chart overview
    for n, o in (("body", obs["body"][0]), ("head", ho), ("wing", wo), ("hard", po)):
        o2 = [o, to] if n == "head" else [o]
        lines = [uv_of(x).reshape(len(x.data.polygons), -1, 2) for x in o2]
        np.savez(os.path.join(W, f"uvplot_{n}.npz"), *lines)
