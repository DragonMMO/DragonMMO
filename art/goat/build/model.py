"""The low-poly goat. model.py -- workdir remesh SEED FACES | pick | build
`remesh` and `pick` roll new quad layouts for the doe and choose one; the chosen one is kept in retopo.npz. `build` fits that layout
to the buck and the kid, cuts the UV charts and packs everything into one texture. The general tools for that are the sheep's."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *  # noqa: F403
import bpy, stage, shape, parts
from mathutils.bvhtree import BVHTree
M = sheep("model"); log = M.log
K, HEAD_GAIN, LEG_GAIN = 30.0, 2.9, 2.0                         # the remesher rejects very short edges, and head and legs get more faces


# ---- remeshing the doe -----------------------------------------------------------------------------------------------------
def inflate(sh, p):
    """Blows up the head and thickens the legs, so that even quads come out finer there."""
    q = p.copy(); h = sh.head_inv(p); q += (p - sh.HEAD_ORG) * ((HEAD_GAIN - 1) * ss(-.05, .30, h[:, 1]) * ss(-.62, -.42, h[:, 2]))[:, None]
    for J in ([sh.FORE[k] for k in ("elbow", "knee", "fetlock", "hoof")], [sh.HIND[k] for k in ("stifle", "hock", "fetlock", "hoof")]):
        J = np.array(J); o = np.argsort(J[:, 2]); z = p[:, 2]; m = (np.abs(p[:, 1] - J[:, 1].mean()) < .18) & (z < .40); w = (LEG_GAIN - 1) * ss(.38, .27, z) * m; s = np.sign(p[:, 0])
        for k in (0, 1): c = np.interp(z, J[o, 2], J[o, k]) * (s if k == 0 else 1); q[:, k] += (p[:, k] - c) * w
    return q


def remesh(W, seed, target):
    sh = shape.Goat("Doe", fine=False); v, f = sh.S.mesh(*sh.bounds(), .0032); v = sh.S.project(v, 2)[0]; w = inflate(sh, v)
    ob = stage.mesh("w", w, f, smooth=False); bpy.context.view_layer.objects.active = ob; ob.select_set(True); ob.data.remesh_voxel_size = .0060; bpy.ops.object.voxel_remesh()
    m = ob.modifiers.new("s", "SMOOTH"); m.factor, m.iterations = .5, 4; bpy.ops.object.modifier_apply(modifier="s"); ob.data.vertices.foreach_set("co", (M.coords(ob.data) * K).ravel()); ob.data.update()
    ob.data.use_mirror_x = True; r = bpy.ops.object.quadriflow_remesh(use_mesh_symmetry=True, mode="FACES", target_faces=target, seed=seed); assert r == {"FINISHED"}, "remesh failed"
    q, F = M.coords(ob.data) / K, M.quads(ob.data); assert np.isfinite(q).all() and np.abs(q).max() < 5, "blew up"
    tris = np.vstack([f[:, [0, 1, 2]], f[:, [0, 2, 3]]]); tree = BVHTree.FromPolygons(w.tolist(), tris.tolist()); hit = [tree.find_nearest(c) for c in q.tolist()]; t = tris[[h[2] for h in hit]]; r = np.array([h[0] for h in hit]) - w[t[:, 0]]
    e1, e2 = w[t[:, 1]] - w[t[:, 0]], w[t[:, 2]] - w[t[:, 0]]; a, b, c, x, y = (e1 * e1).sum(1), (e1 * e2).sum(1), (e2 * e2).sum(1), (r * e1).sum(1), (r * e2).sum(1); d = np.maximum(a * c - b * b, 1e-20)
    v = v[t[:, 0]] + (v[t[:, 1]] - v[t[:, 0]]) * np.clip((c * x - b * y) / d, 0, 1)[:, None] + (v[t[:, 2]] - v[t[:, 0]]) * np.clip((a * y - b * x) / d, 0, 1)[:, None]
    # left half only: the right one is its exact mirror
    F = F[v[F][:, :, 0].mean(1) > 0]; e = np.sort(np.stack([F, np.roll(F, -1, 1)], 2).reshape(-1, 2), 1); u, cnt = np.unique(e, axis=0, return_counts=True); rim = np.unique(u[cnt == 1]); v[rim, 0] = 0
    used = np.unique(F); re = np.full(len(v), -1); re[used] = np.arange(len(used)); v, F = v[used], re[F]; inner = np.setdiff1d(np.arange(len(v)), re[rim]); v[inner, 0] = np.maximum(v[inner, 0], 1e-3)
    g = np.cross(v[F[:, 1]] - v[F[:, 0]], v[F[:, 3]] - v[F[:, 0]]); F = F[:, ::-1] if (g * sh.S.grad(v[F[:, 0]])).sum(1).mean() < 0 else F
    v = M.settle(sh.S, v, F, 14); bad = M.folds(sh.S, v, F); far = np.abs(sh.S.eval(v[F].mean(1))) / np.linalg.norm(v[F[:, 0]] - v[F[:, 2]], axis=1)
    np.savez(os.path.join(W, f"cand_{seed}_{target}.npz"), v=v.astype(np.float32), f=F, score=[len(bad), int((far > .20).sum()), int((cnt > 2).sum())]); log("candidate", seed, target, "half faces", len(F), "folded", len(bad), "torn", int((far > .20).sum()))


# ---- the same mesh on the buck and the kid ---------------------------------------------------------------------------------
def marks(sh):
    """Points that mean the same on every form, in the same order."""
    S, P, z = sh.S, [], sh.size; add = lambda p: P.append(np.atleast_2d(p)); a = np.radians(np.arange(-90, 91, 22.5)); ring = np.c_[np.cos(a), a * 0, np.sin(a)]; at = lambda R, i: np.array([0, *[np.interp(i, np.arange(len(R)), R[:, k]) for k in (0, 1)]])
    for i in np.linspace(0, len(sh.TRUNK) - 1, 17): c = at(sh.TRUNK, i); add(c); add(M.cast(S, c, ring, .5 * z))
    d = unit(np.array([0, *(sh.NECK[4, :2] - sh.NECK[0, :2])])); u = np.cross(V(1, 0, 0), d)
    for i in np.linspace(1, 4, 8): c = at(sh.NECK, i); add(c); add(M.cast(S, c, np.outer(np.cos(a), V(1, 0, 0)) + np.outer(np.sin(a), u), .4 * z))
    a = np.arange(8) * np.pi / 4
    for J in ([sh.FORE[k] for k in ("shoulder", "elbow", "knee", "fetlock", "hoof")], [sh.HIND[k] for k in ("hip", "stifle", "hock", "fetlock", "hoof")]):
        for k, (p, q) in enumerate(zip(J[:-1], J[1:])):
            ax = unit(q - p); u = unit(np.cross(ax, V(0, 1, 0))); w = np.cross(ax, u)
            for t in ((.3, .7) if k < 1 else (0, .2, .4, .6, .8) if k < 3 else (0, .4, .75)): c = p + (q - p) * t; add(c); add(M.cast(S, c, np.outer(np.cos(a), u) + np.outer(np.sin(a), w), .22 * z))
    for p in spline(sh.TAIL, 3): add(p); add(M.cast(S, p, np.array([V(1, 0, 0), V(0, 1, .3)]), .10 * z))
    add(M.cast(S, sh.TAIL[-1], unit(sh.TAIL[-1] - sh.TAIL[-2])[None], .15 * z)); R = sh.head_rot(); H, b = sh.head_pt, sh.bend; a = np.radians([-90, -65, -40, -15, 10, 35, 60, 90]); ring = np.c_[np.cos(a), a * 0, np.sin(a)]
    for f in (.12, .24, .36, .48, .60, .70, .80, .88, .94): c = b(V(0, f, -.01 - .09 * f)); q = M.cast(S, H(c), ring @ R.T, .5 * sh.HEAD_S); h = sh.head_inv(q); q[np.linalg.norm(h - sh.EYE_C, axis=1) < 1.8 * sh.eye_r] = np.nan; add(H(c)); add(q)
    add(M.cast(S, H(b(V(0, .85, -.10))), np.array([V(0, 1, 0), V(.4, 1, 0), V(.4, 1, .5), V(.3, 1, -.4), V(0, 1, .6), V(0, 1, -.5)]) @ R.T, .4 * sh.HEAD_S))
    e, r, (u, w), d = sh.EYE_C, sh.eye_r, sh.eye_axes, sh.EYE_DIR; a = np.arange(12) * np.pi / 6
    for k in (0, .5, .95, 1.4): add(M.cast(S, H(e - d * r * .5), (np.outer(np.cos(a) * k, u) + np.outer(np.sin(a) * k * .85, w) + d)[:12 if k else 1] @ R.T, r * 4 * sh.HEAD_S))
    return np.vstack(P)


def fit(v, F, a, b):
    pa, pb = marks(a), marks(b); ok = np.isfinite(pa).all(1) & np.isfinite(pb).all(1); pa, pb = pa[ok], pb[ok]; near = np.linalg.norm(pa[:, None] - pa[None], axis=2) + 9 * np.tri(len(pa)); keep = near.min(0) > .003; pa, pb = pa[keep], pb[keep]
    mid = v[:, 0] == 0; e = edges(F); v0 = v.astype(float); w = M.warp(pa, pb, v0); w[mid, 0] = 0; log(b.form, "landmarks", len(pa), "of", len(ok), "| gap after the warp, mm", np.round(1e3 * np.percentile(np.abs(b.S.eval(w)), [50, 99]), 1)); s = b.size
    for i in range(8): u = spread(w - v0 * s, e, 2, .4); w = v0 * s + u; w[mid, 0] = 0; w = b.S.project(w, 3, maxstep=.03)[0].astype(float); w[mid, 0] = 0
    return M.settle(b.S, w, F, 2, .25)


# ---- charts --------------------------------------------------------------------------------------------------------------------
def charts(sh, v, F):
    """Label of every face: side of the body, inside of the upper legs, lower legs outside and inside, head."""
    c = v[F].mean(1); n = np.cross(v[F[:, 2]] - v[F[:, 0]], v[F[:, 3]] - v[F[:, 1]]); n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12); h = sh.head_inv(c); lab = np.zeros(len(F), int); hind = c[:, 1] > 0; leg = c[:, 2] < np.where(hind, .43, .415); low = c[:, 2] < np.where(hind, .335, .320)
    J = np.where(hind, np.interp(c[:, 2], [.292, .476], [.066, .090]), .073); lab[leg & (c[:, 0] < J) & (n[:, 0] < -.1)] = 1; lab[low] = 3; lab[low & (n[:, 0] < 0)] = 4; lab[(lab > 0) & hind] += 4; lab[(h[:, 1] > .0) & (h[:, 2] > -.5) & (c[:, 1] < -.45)] = 9
    nb = M.adjacency(F)
    for _ in range(12):
        w = np.zeros((len(F), 10)); w[np.arange(len(F)), lab] = 1.6
        for j in range(4): m = nb[:, j] >= 0; w[np.flatnonzero(m), lab[nb[m, j]]] += 1
        lab = w.argmax(1)
    while True:                                                 # islands too small for a chart join their neighbour
        comp = np.full(len(F), -1); k = 0
        for i in range(len(F)):
            if comp[i] >= 0: continue
            st = [i]; comp[i] = k
            while st:
                for y in nb[st.pop()]:
                    if y >= 0 and comp[y] < 0 and lab[y] == lab[i]: comp[y] = k; st.append(y)
            k += 1
        size = np.bincount(comp); small = np.flatnonzero(size < 30)
        if not len(small): return lab, comp
        i = np.flatnonzero(comp == small[size[small].argmin()]); y = nb[i]; y = y[y >= 0]; y = y[comp[y] != comp[i[0]]]; lab[i] = np.bincount(lab[y]).argmax()


def hide(sh, x, v, P, E):
    """A kid has no long hair but at the tail. The rest of it waits inside the body, where the same skin is as on the doe, so that it stays there when the kid moves."""
    for k, p in P.items():
        if p["name"] != "hair" or k == "tail": continue
        r, u = E[k]["root"], E[k]["v"] - E[k]["root"]; near = np.argsort(np.linalg.norm(v[:, None] - r[None], axis=2), 0)[:4].T; g = 1 / np.maximum(np.linalg.norm(v[near] - r[:, None], axis=2), 1e-3); q, n = sh.S.project((x[near] * (g / g.sum(1, keepdims=True))[..., None]).sum(1), 2); q = q - n * .012 * sh.size + u * .12; q[:, 0] = np.maximum(q[:, 0], 0); p["v"] = q


GAIN = dict(ear=1.4, horn=.85, hoof=1.25, hair=.75)              # texels per metre against the trunk


def layout(sh, v, F):
    lab, comp = charts(sh, v, F); ob = stage.mesh("body", v, F); me = ob.data; ei = np.empty(len(me.loops), np.int32); me.loops.foreach_get("edge_index", ei); lo, hi = np.full(len(me.edges), 1 << 30), np.full(len(me.edges), -1); L = np.repeat(comp, 4); np.minimum.at(lo, ei, L); np.maximum.at(hi, ei, L); me.edges.foreach_set("use_seam", lo != hi)
    me.uv_layers.new(name="UVMap"); M.edit([ob], lambda: bpy.ops.uv.unwrap(method="MINIMUM_STRETCH", iterations=200, fill_holes=True, margin=.002)); uv = M.uv_of(ob).reshape(-1, 4, 2); a3 = M.area3(v, F); gain = np.array([1.0, .62, 0, 1.0, .85, .62, 0, 1.0, .85, 1.75])
    for k in np.unique(comp): m = comp == k; uv[m] *= np.sqrt(a3[m].sum() / M.area2(uv[m]).sum()) * gain[lab[m][0]]           # texels per metre, the same in every chart except where it pays
    M.set_uv(ob, uv); P = parts.build(shape.Goat("Buck", fine=False)); obs = [ob]                                                # the buck's horns and hair are the largest
    for n, p in P.items(): o = stage.mesh(n, p["v"], p["f"]); M.set_uv(o, p["uv"] * GAIN[p["name"]] / SIZE["Buck"]); obs.append(o)
    M.edit(obs, lambda: bpy.ops.uv.pack_islands(rotate=True, rotate_method="ANY", scale=True, margin_method="FRACTION", margin=.0025, shape_method="CONCAVE")); U = [M.uv_of(o) for o in obs]; q = U[0].reshape(-1, 4, 2); log("charts", len(np.unique(comp)), np.bincount(lab), "| texture used", f"{sum(M.area2(u.reshape(-1, 4, 2)).sum() for u in U):.0%}", "| texels per mm at 2048:", round(float(np.median(np.sqrt(M.area2(q) / a3)[lab == 0])) * 2.048, 2)); return lab, U


def build(W):
    d = np.load(os.path.join(W, "low.npz")); sh = {f: shape.Goat(f, fine=False) for f in FORMS}; e = sh["Doe"]; v, F = d["v"].astype(float), d["f"].astype(int); v = M.settle(e.S, v, F, 1, .1); lab, U = layout(e, v, F); out = {}
    for f in FORMS: x = v if f == "Doe" else fit(v, F, e, sh[f]); P = parts.build(sh[f]); hide(sh[f], x, v, P, parts.build(e)) if f == "Kid" else None; vs = [x] + [p["v"] for p in P.values()]; out[f] = np.vstack(vs).astype(np.float32); out["lean_" + f] = np.vstack([sh[f].S.project(p["root"], 2)[1] if "root" in p else p["v"] * 0 for p in P.values()]).astype(np.float32); log(f, "folded faces:", len(M.folds(sh[f].S, x, F)))
    P = list(parts.build(sh["Buck"]).values()); off = np.cumsum([0] + [len(x) for x in vs]); f = [F] + [p["f"] for p in P]; np.savez(os.path.join(W, "model.npz"), f=np.vstack([a + o for a, o in zip(f, off)]), uv=np.vstack(U), t=np.vstack([np.zeros((F.size, 2))] + [p["t"] for p in P]), part=np.concatenate([np.full(len(a), i) for i, a in enumerate(f)]), vpart=np.concatenate([np.full(len(x), i) for i, x in enumerate(vs)]),
             deep=np.concatenate([p["deep"] if "deep" in p else np.ones(len(p["v"])) for p in P]), root=np.vstack([p["root"] if "root" in p else p["v"] for p in parts.build(e).values()]), name=np.array(["body"] + [p["name"] for p in P]), key=np.array(["body"] + list(parts.build(e))), nbody=len(v), label=lab, mid=v[:, 0] == 0, **out)
    log("saved: body", len(F), "+ parts", sum(len(p["f"]) for p in P), "quads for each half, so", 4 * sum(len(a) for a in f), "triangles")


if __name__ == "__main__":
    stage.reset(); W, mode = argv[:2]
    if mode == "remesh": remesh(W, int(argv[2]), int(argv[3]))
    else: {"pick": M.pick, "build": build}[mode](W)
