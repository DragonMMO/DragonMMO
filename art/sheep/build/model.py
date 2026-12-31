"""The low-poly sheep. model.py -- workdir remesh SEED FACES | pick | build
`remesh` and `pick` roll new quad layouts for the ewe and choose one; the chosen one is kept in retopo.npz. `build` fits that layout
to the ram and the lamb, cuts the UV charts and packs everything into one texture."""
import glob, os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *  # noqa: F403
import bpy, stage, shape, parts
from mathutils.bvhtree import BVHTree
from retopo_util import mirrored

t0 = time.time(); log = lambda *a: print(f"[{time.time() - t0:5.1f}s]", *a, flush=True)
K, HEAD_GAIN, LEG_GAIN = 30.0, 3.0, 1.9                         # the remesher rejects very short edges, and head and legs get more faces


def coords(me): a = np.empty(len(me.vertices) * 3, np.float32); me.vertices.foreach_get("co", a); return a.reshape(-1, 3)
def quads(me):
    n = np.empty(len(me.polygons), np.int32); me.polygons.foreach_get("loop_total", n); assert (n == 4).all(), "expected quads"
    a = np.empty(len(me.loops), np.int32); me.loops.foreach_get("vertex_index", a); return a.reshape(-1, 4)


# ---- remeshing the ewe ---------------------------------------------------------------------------------------------------
def inflate(sh, p):
    """Blows up the head and thickens the legs, so that even quads come out finer there."""
    q = p.copy(); h = sh.head_inv(p); q += (p - sh.HEAD_ORG) * ((HEAD_GAIN - 1) * ss(-.05, .30, h[:, 1]) * ss(-.62, -.42, h[:, 2]))[:, None]
    for J in ((sh.FORE["elbow"], sh.FORE["knee"], sh.FORE["fetlock"], sh.FORE["hoof"]), (sh.HIND["stifle"], sh.HIND["hock"], sh.HIND["fetlock"], sh.HIND["hoof"])):
        J = np.array(J); o = np.argsort(J[:, 2]); z = p[:, 2]; m = (np.abs(p[:, 1] - J[:, 1].mean()) < .20) & (z < .36); w = (LEG_GAIN - 1) * ss(.34, .24, z) * m; s = np.sign(p[:, 0])
        for k in (0, 1): c = np.interp(z, J[o, 2], J[o, k]) * (s if k == 0 else 1); q[:, k] += (p[:, k] - c) * w
    return q


def remesh(W, seed, target):
    sh = shape.Sheep("Ewe", lumps=False, fine=False); v, f = sh.S.mesh(*sh.bounds(), .0035); v = sh.S.project(v, 2)[0]; w = inflate(sh, v)
    ob = stage.mesh("w", w, f, smooth=False); bpy.context.view_layer.objects.active = ob; ob.select_set(True); ob.data.remesh_voxel_size = .0065; bpy.ops.object.voxel_remesh()
    m = ob.modifiers.new("s", "SMOOTH"); m.factor, m.iterations = .5, 4; bpy.ops.object.modifier_apply(modifier="s"); ob.data.vertices.foreach_set("co", (coords(ob.data) * K).ravel()); ob.data.update()
    ob.data.use_mirror_x = True; r = bpy.ops.object.quadriflow_remesh(use_mesh_symmetry=True, mode="FACES", target_faces=target, seed=seed); assert r == {"FINISHED"}, "remesh failed"
    q, F = coords(ob.data) / K, quads(ob.data); assert np.isfinite(q).all() and np.abs(q).max() < 5, "blew up"
    tris = np.vstack([f[:, [0, 1, 2]], f[:, [0, 2, 3]]]); tree = BVHTree.FromPolygons(w.tolist(), tris.tolist()); hit = [tree.find_nearest(c) for c in q.tolist()]; t = tris[[h[2] for h in hit]]; r = np.array([h[0] for h in hit]) - w[t[:, 0]]
    e1, e2 = w[t[:, 1]] - w[t[:, 0]], w[t[:, 2]] - w[t[:, 0]]; a, b, c, x, y = (e1 * e1).sum(1), (e1 * e2).sum(1), (e2 * e2).sum(1), (r * e1).sum(1), (r * e2).sum(1); d = np.maximum(a * c - b * b, 1e-20)
    v = v[t[:, 0]] + (v[t[:, 1]] - v[t[:, 0]]) * np.clip((c * x - b * y) / d, 0, 1)[:, None] + (v[t[:, 2]] - v[t[:, 0]]) * np.clip((a * y - b * x) / d, 0, 1)[:, None]
    # left half only: the right one is its exact mirror
    F = F[v[F][:, :, 0].mean(1) > 0]; e = np.sort(np.stack([F, np.roll(F, -1, 1)], 2).reshape(-1, 2), 1); u, cnt = np.unique(e, axis=0, return_counts=True); rim = np.unique(u[cnt == 1]); v[rim, 0] = 0
    used = np.unique(F); re = np.full(len(v), -1); re[used] = np.arange(len(used)); v, F = v[used], re[F]; inner = np.setdiff1d(np.arange(len(v)), re[rim]); v[inner, 0] = np.maximum(v[inner, 0], 1e-3)
    g = np.cross(v[F[:, 1]] - v[F[:, 0]], v[F[:, 3]] - v[F[:, 0]]); F = F[:, ::-1] if (g * sh.S.grad(v[F[:, 0]])).sum(1).mean() < 0 else F
    v = settle(sh.S, v, F, 14); bad = folds(sh.S, v, F); far = np.abs(sh.S.eval(v[F].mean(1))) / np.linalg.norm(v[F[:, 0]] - v[F[:, 2]], axis=1)
    np.savez(os.path.join(W, f"cand_{seed}_{target}.npz"), v=v.astype(np.float32), f=F, score=[len(bad), int((far > .20).sum()), int((cnt > 2).sum())]); log("candidate", seed, target, "half faces", len(F), "folded", len(bad), "torn", int((far > .20).sum()))


def folds(S, v, F, lim=.05):
    n = S.grad(v[F].mean(1)); n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-9); lo = np.ones(len(F))
    for i in range(4): x = np.cross(v[F[:, (i + 1) % 4]] - v[F[:, i]], v[F[:, (i + 3) % 4]] - v[F[:, i]]); lo = np.minimum(lo, (x * n).sum(1) / np.maximum(np.linalg.norm(x, axis=1), 1e-12))
    return np.flatnonzero(lo < lim)


def settle(S, v, F, it, k=.45, step=.02):
    """Evens out the quads along the surface of a sculpt. Works on the left half and keeps its rim on the midline."""
    mid = v[:, 0] == 0; vf, Ff, mir = mirrored(v.astype(np.float32), F); e = edges(Ff); n = len(v); vf = vf.astype(float)
    def fix(x): x[:n][mid, 0] = 0; x[:n][~mid, 0] = np.maximum(x[:n][~mid, 0], 2e-4); x[mir[:n]] = x[:n] * MX; return x
    for i in range(it): vf = fix(spread(vf, e, 1, k)); vf = fix(S.project(vf, 2, maxstep=step)[0].astype(float))
    for i in range(40):                                         # smooth what is still folded in tight corners
        bad = folds(S, vf, Ff)
        if not len(bad): break
        z = np.zeros((len(vf), 1)); z[Ff[bad].ravel()] = 1; z = np.clip(spread(z, e, 2) * 3, 0, 1); vf = fix(vf + (spread(vf, e, 2, .6) - vf) * z); w = z[:, 0] > 0
        if i < 28: vf[w] = S.project(vf[w], 1, maxstep=.004)[0]; vf = fix(vf)
    return vf[:n]


def pick(W):
    R = sorted((tuple(np.load(c)["score"]), c) for c in glob.glob(os.path.join(W, "cand_*.npz")))
    for s, c in R[:5]: log(os.path.basename(c), "folded, torn, not a surface:", [int(x) for x in s])
    d = np.load(R[0][1]); np.savez_compressed(os.path.join(W, "low.npz"), v=d["v"], f=d["f"].astype(np.uint16))


# ---- the same mesh on the ram and the lamb ---------------------------------------------------------------------------------
def cast(S, o, d, r, n=120):
    """First way out of the flesh along each ray."""
    o, d = np.broadcast_arrays(np.asarray(o, float), np.asarray(d, float)); d = d / np.linalg.norm(d, axis=1, keepdims=True); t = np.linspace(0, r, n); f = S.eval((o[:, None] + d[:, None] * t[None, :, None]).reshape(-1, 3)).reshape(len(o), n)
    out = (f[:, :-1] < 0) & (f[:, 1:] >= 0); j = np.argmax(out, 1); k = np.arange(len(o)); a, b = f[k, j], f[k, j + 1]; return o + d * (t[j] + (t[1] - t[0]) * np.where(out.any(1), -a / np.where(b == a, 1, b - a), np.nan))[:, None]


def marks(sh):
    """Points that mean the same on every form, in the same order."""
    S, P, z = sh.S, [], sh.size; add = lambda p: P.append(np.atleast_2d(p)); a = np.radians(np.arange(-90, 91, 22.5)); ring = np.c_[np.cos(a), a * 0, np.sin(a)]
    for i in np.linspace(0, len(sh.TRUNK) - 1, 15): c = np.array([0, *[np.interp(i, np.arange(len(sh.TRUNK)), sh.TRUNK[:, k]) for k in (0, 1)]]); add(c); add(cast(S, c, ring, .5 * z))
    for i in np.linspace(1, len(sh.NECK) - 1, 7): c = np.array([0, *[np.interp(i, np.arange(len(sh.NECK)), sh.NECK[:, k]) for k in (0, 1)]]); d = unit(np.array([0, *(sh.NECK[-1, :2] - sh.NECK[0, :2])])); u = np.cross(V(1, 0, 0), d); add(c); add(cast(S, c, np.outer(np.cos(a), V(1, 0, 0)) + np.outer(np.sin(a), u), .4 * z))
    a = np.arange(8) * np.pi / 4
    for J in ([sh.FORE[k] for k in ("shoulder", "elbow", "knee", "fetlock", "hoof")], [sh.HIND[k] for k in ("hip", "stifle", "hock", "fetlock", "hoof")]):
        for k, (p, q) in enumerate(zip(J[:-1], J[1:])):
            ax = unit(q - p); u = unit(np.cross(ax, V(0, 1, 0))); w = np.cross(ax, u)
            for t in ((.3, .7) if k < 1 else (0, .2, .4, .6, .8) if k < 3 else (0, .4, .75)): c = p + (q - p) * t; add(c); add(cast(S, c, np.outer(np.cos(a), u) + np.outer(np.sin(a), w), .22 * z))
    for p in spline(sh.TAIL, 3): add(p); add(cast(S, p, np.array([V(1, 0, 0), V(0, 1, .3)]), .12 * z))
    add(cast(S, sh.TAIL[-1], V(0, 0, -1)[None], .15 * z)); R = sh.head_rot(); H, b = sh.head_pt, sh.bend; a = np.radians([-90, -65, -40, -15, 10, 35, 60, 90]); ring = np.c_[np.cos(a), a * 0, np.sin(a)]
    for f in (.0, .12, .24, .36, .48, .60, .70, .80, .88, .94): c = b(V(0, f, -.02 - .10 * f)); q = cast(S, H(c), ring @ R.T, .5 * sh.HEAD_S); h = sh.head_inv(q); q[np.linalg.norm(h - sh.EYE_C, axis=1) < 1.8 * sh.eye_r] = np.nan; add(H(c)); add(q)
    add(cast(S, H(b(V(0, .85, -.10))), np.array([V(0, 1, 0), V(.4, 1, 0), V(.4, 1, .5), V(.3, 1, -.4), V(0, 1, .6), V(0, 1, -.5)]) @ R.T, .4 * sh.HEAD_S))
    e, r, (u, w), d = sh.EYE_C, sh.eye_r, sh.eye_axes, sh.EYE_DIR; a = np.arange(12) * np.pi / 6
    for k in (0, .5, .95, 1.4): add(cast(S, H(e - d * r * .5), (np.outer(np.cos(a) * k, u) + np.outer(np.sin(a) * k * .85, w) + d)[:12 if k else 1] @ R.T, r * 4 * sh.HEAD_S))
    return np.vstack(P)


def warp(a, b, p, lam=2e-4):
    """Smoothest displacement that carries the points a onto b."""
    A = np.vstack([a, a * MX]); D = np.vstack([b - a, (b - a) * MX]); n = len(A); k = np.linalg.norm(A[:, None] - A[None], axis=2) - lam * np.eye(n) * n / 100; Q = np.c_[np.ones(n), A]
    x = np.linalg.solve(np.block([[k, Q], [Q.T, np.zeros((4, 4))]]), np.vstack([D, np.zeros((4, 3))])); return p + np.linalg.norm(p[:, None] - A[None], axis=2) @ x[:n] + np.c_[np.ones(len(p)), p] @ x[n:]


def fit(v, F, a, b):
    pa, pb = marks(a), marks(b); ok = np.isfinite(pa).all(1) & np.isfinite(pb).all(1); pa, pb = pa[ok], pb[ok]; near = np.linalg.norm(pa[:, None] - pa[None], axis=2) + 9 * np.tri(len(pa)); keep = near.min(0) > .003; pa, pb = pa[keep], pb[keep]
    mid = v[:, 0] == 0; e = edges(F); v0 = v.astype(float); w = warp(pa, pb, v0); w[mid, 0] = 0; log(b.form, "landmarks", len(pa), "of", len(ok), "| gap after the warp, mm", np.round(1e3 * np.percentile(np.abs(b.S.eval(w)), [50, 99]), 1))
    s = b.size
    for i in range(8): u = spread(w - v0 * s, e, 2, .4); w = v0 * s + u; w[mid, 0] = 0; w = b.S.project(w, 3, maxstep=.03)[0].astype(float); w[mid, 0] = 0
    return settle(b.S, w, F, 2, .25)


# ---- charts --------------------------------------------------------------------------------------------------------------------
def adjacency(F):
    e = np.sort(np.stack([F, np.roll(F, -1, 1)], 2).reshape(-1, 2), 1); _, inv = np.unique(e, axis=0, return_inverse=True); inv = inv.ravel(); o = np.argsort(inv, kind="stable"); s = inv[o]; same = np.flatnonzero(s[1:] == s[:-1]); nb = np.full(F.size, -1); a, b = o[same], o[same + 1]; nb[a], nb[b] = b // 4, a // 4; return nb.reshape(F.shape)


def charts(sh, v, F):
    """Label of every face: side of the body, inside of the upper legs, lower legs outside and inside, head."""
    c = v[F].mean(1); n = np.cross(v[F[:, 2]] - v[F[:, 0]], v[F[:, 3]] - v[F[:, 1]]); n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12); h = sh.head_inv(c); lab = np.zeros(len(F), int); hind = c[:, 1] > 0; leg = c[:, 2] < .335; low = c[:, 2] < np.where(hind, .265, .285)
    J = np.where(hind, sh.HIND["stifle"][0], sh.FORE["elbow"][0]); lab[leg & (c[:, 0] < J) & (n[:, 0] < -.1)] = 1; lab[low] = 3; lab[low & (n[:, 0] < 0)] = 4; lab[(lab > 0) & hind] += 4; bare = (sh.skin.eval(c) < sh.fleece.eval(c)) & (h[:, 1] > -.1) & (h[:, 2] > -.5); lab[bare | ((h[:, 1] > .22) & (h[:, 2] > -.42))] = 9
    nb = adjacency(F)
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


def uv_of(ob): a = np.empty(len(ob.data.loops) * 2, np.float32); ob.data.uv_layers["UVMap"].uv.foreach_get("vector", a); return a.reshape(-1, 2)
def set_uv(ob, uv): l = ob.data.uv_layers.get("UVMap") or ob.data.uv_layers.new(name="UVMap"); l.uv.foreach_set("vector", np.asarray(uv, np.float32).ravel())
def area2(q): return .5 * np.abs((q[:, 2, 0] - q[:, 0, 0]) * (q[:, 3, 1] - q[:, 1, 1]) - (q[:, 3, 0] - q[:, 1, 0]) * (q[:, 2, 1] - q[:, 0, 1]))
def area3(v, F): return .5 * np.linalg.norm(np.cross(v[F[:, 2]] - v[F[:, 0]], v[F[:, 3]] - v[F[:, 1]]), axis=1)


def edit(obs, *ops):
    bpy.ops.object.select_all(action="DESELECT"); [o.select_set(True) for o in obs]; bpy.context.view_layer.objects.active = obs[0]; bpy.ops.object.mode_set(mode="EDIT"); bpy.ops.mesh.select_all(action="SELECT"); bpy.ops.uv.select_all(action="SELECT"); [o() for o in ops]; bpy.ops.object.mode_set(mode="OBJECT")


def layout(sh, v, F):
    lab, comp = charts(sh, v, F); ob = stage.mesh("body", v, F); me = ob.data; ei = np.empty(len(me.loops), np.int32); me.loops.foreach_get("edge_index", ei); lo, hi = np.full(len(me.edges), 1 << 30), np.full(len(me.edges), -1); L = np.repeat(comp, 4); np.minimum.at(lo, ei, L); np.maximum.at(hi, ei, L); me.edges.foreach_set("use_seam", lo != hi)
    me.uv_layers.new(name="UVMap"); edit([ob], lambda: bpy.ops.uv.unwrap(method="MINIMUM_STRETCH", iterations=200, fill_holes=True, margin=.002)); uv = uv_of(ob).reshape(-1, 4, 2); a3 = area3(v, F); gain = np.array([1.0, .62, 0, 1.0, .85, .62, 0, 1.0, .85, 1.75])
    for k in np.unique(comp): m = comp == k; uv[m] *= np.sqrt(a3[m].sum() / area2(uv[m]).sum()) * gain[lab[m][0]]            # texels per metre, the same in every chart except where it pays
    set_uv(ob, uv); P = parts.build(shape.Sheep("Ram", lumps=False)); obs = [ob]
    for n, p in P.items(): o = stage.mesh(n, p["v"], p["f"]); set_uv(o, p["uv"] * dict(ear=1.5, horn=1.0).get(n, 1.35)); obs.append(o)
    edit(obs, lambda: bpy.ops.uv.pack_islands(rotate=True, rotate_method="ANY", scale=True, margin_method="FRACTION", margin=.0025, shape_method="CONCAVE")); U = [uv_of(o) for o in obs]; q = U[0].reshape(-1, 4, 2); log("charts", len(np.unique(comp)), np.bincount(lab), "| texture used", f"{sum(area2(u.reshape(-1, 4, 2)).sum() for u in U):.0%}", "| texels per mm at 2048:", round(float(np.median(np.sqrt(area2(q) / a3)[lab == 0])) * 2.048, 2)); return lab, U


def build(W):
    d = np.load(os.path.join(W, "low.npz")); sh = {f: shape.Sheep(f, lumps=False, fine=False) for f in FORMS}; e = sh["Ewe"]; v, F = d["v"].astype(float), d["f"].astype(int); v = settle(e.S, v, F, 1, .1); lab, U = layout(e, v, F); out = {}
    for f in FORMS:
        x = v if f == "Ewe" else fit(v, F, e, sh[f]); full = shape.Sheep(f, fine=False); keep = x.copy(); mid = x[:, 0] == 0; x = full.S.project(x, 3, maxstep=.012)[0].astype(float); x[mid, 0] = 0; x[~mid, 0] = np.maximum(x[~mid, 0], 2e-4)                          # out onto the clumps
        bad = folds(full.S, x, F, -.2); i = np.unique(F[bad]); x[i] = keep[i]; P = parts.build(sh[f]); vs = [x] + [p["v"] for p in P.values()]; out[f] = np.vstack(vs).astype(np.float32); log(f, "faces that fell back to the smooth sculpt:", len(bad))
    P = list(P.values()); off = np.cumsum([0] + [len(x) for x in vs]); f = [F] + [p["f"] for p in P]; np.savez(os.path.join(W, "model.npz"), f=np.vstack([a + o for a, o in zip(f, off)]), uv=np.vstack(U), t=np.vstack([np.zeros((F.size, 2))] + [p["t"] for p in P]), part=np.concatenate([np.full(len(a), i) for i, a in enumerate(f)]), vpart=np.concatenate([np.full(len(x), i) for i, x in enumerate(vs)]),
             name=np.array(["body"] + [p["name"] for p in P]), nbody=len(v), label=lab, mid=v[:, 0] == 0, **out)
    log("saved: body", len(F), "+ parts", sum(len(p["f"]) for p in P), "quads for each half")


if __name__ == "__main__":
    stage.reset(); W, mode = argv[:2]
    if mode == "remesh": remesh(W, int(argv[2]), int(argv[3]))
    else: {"pick": pick, "build": build}[mode](W)
