"""Stage 1: sculpt -> clean, symmetric quad mesh with extra density in the head and feet.
blender -b -P retopo.py -- workdir prep | remesh SEED FACES | finish | shots | mend"""
import sys, os, time, glob, heapq
sys.path.insert(0, os.path.dirname(__file__))
import bpy
import numpy as np
from mathutils.bvhtree import BVHTree
import stage, shape
from shape import V, ARM, LEG, head_inv
from retopo_util import mirrored

argv = sys.argv[sys.argv.index("--") + 1:]
W, MODE = argv[0], argv[1] if len(argv) > 1 else ""
HEAD_GAIN, FOOT_GAIN = 3.0, 1.7
K = 40.0                                                        # the remesher rejects edges shorter than 1e-4 units
t0 = time.time()
log = lambda *a: print(f"[{time.time() - t0:5.1f}s]", *a, flush=True)
ss = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - a) / (b - a), 0, 1))
path = lambda n: os.path.join(W, n)


def warp(p):
    q = p.copy()
    f = head_inv(p)[:, 1]
    q += (p - shape.HEAD_ORG) * ((HEAD_GAIN - 1) * ss(-.02, .30, f) * (p[:, 1] < -2.6))[:, None]
    for c, hi in ((ARM["wrist"], ARM["wrist"][2]), (LEG["hock"], .55)):
        for s in (1, -1):
            o = V(c[0] * s, c[1], hi)
            m = (np.abs(p[:, 1] - c[1]) < .9) & (p[:, 0] * s > 0) & (np.abs(p[:, 0] - o[0]) < .6)
            q += (p - o) * ((FOOT_GAIN - 1) * ss(0, .30, hi - p[:, 2]) * m)[:, None]
    tl = ss(2.2, 5.5, p[:, 1])                                  # thicken the tail a little so it keeps enough loops
    c = np.interp(p[:, 1], shape.TRUNK[:, 0], shape.TRUNK[:, 1])
    q[:, 0] += p[:, 0] * tl * .8
    q[:, 2] += (p[:, 2] - c) * tl * .8
    return q


def coords(me):
    a = np.empty(len(me.vertices) * 3, np.float32); me.vertices.foreach_get("co", a)
    return a.reshape(-1, 3)


def quads(me):
    a = np.empty(len(me.loops), np.int32); me.loops.foreach_get("vertex_index", a)
    n = np.empty(len(me.polygons), np.int32); me.polygons.foreach_get("loop_total", n)
    assert (n == 4).all(), "expected quads"
    return a.reshape(-1, 4)


def prep(S):
    lo, hi = shape.bounds()
    v, f = S.mesh(lo, hi, .0095)
    v, _ = S.project(v, 2)
    w = warp(v)
    np.savez(path("sculpt.npz"), v=v, w=w, f=f)
    ob = stage.mesh("w", w, f, smooth=False)
    bpy.context.view_layer.objects.active = ob; ob.select_set(True)
    ob.data.remesh_voxel_size = .017                            # even triangles: what the remesher likes
    ob.data.use_remesh_fix_poles = False
    bpy.ops.object.voxel_remesh()
    m = ob.modifiers.new("s", "SMOOTH"); m.factor, m.iterations = .5, 3
    bpy.ops.object.modifier_apply(modifier="s")
    np.savez(path("even.npz"), v=coords(ob.data), f=quads(ob.data))
    log("prep", len(f), "->", len(ob.data.polygons))


def remesh(seed, target):
    d = np.load(path("even.npz"))
    ob = stage.mesh("w", d["v"] * K, d["f"], smooth=False)
    ob.data.use_mirror_x = True
    bpy.context.view_layer.objects.active = ob; ob.select_set(True)
    r = bpy.ops.object.quadriflow_remesh(use_mesh_symmetry=True, mode="FACES", target_faces=target, seed=seed)
    assert r == {"FINISHED"}, "remesh failed"
    c = path(f"cand_{seed}_{target}.npz")
    np.savez(c, q=coords(ob.data) / K, f=quads(ob.data))
    clean(shape.build(), c)
    log("remesh", seed, target, len(ob.data.polygons))


def unwarp(q):
    d = np.load(path("sculpt.npz")); v, w, f = d["v"], d["w"], d["f"]
    tris = np.vstack([f[:, [0, 1, 2]], f[:, [0, 2, 3]]])
    tree = BVHTree.FromPolygons(w.tolist(), tris.tolist())
    hit = [tree.find_nearest(c) for c in q.tolist()]
    co = np.array([h[0] for h in hit]); t = tris[[h[2] for h in hit]]
    a, e1, e2 = w[t[:, 0]], w[t[:, 1]] - w[t[:, 0]], w[t[:, 2]] - w[t[:, 0]]
    r = co - a
    d11, d12, d22 = (e1 * e1).sum(1), (e1 * e2).sum(1), (e2 * e2).sum(1)
    r1, r2 = (r * e1).sum(1), (r * e2).sum(1)
    den = np.maximum(d11 * d22 - d12 * d12, 1e-20)
    b1, b2 = np.clip((d22 * r1 - d12 * r2) / den, 0, 1), np.clip((d11 * r2 - d12 * r1) / den, 0, 1)
    return (v[t[:, 0]] + (v[t[:, 1]] - v[t[:, 0]]) * b1[:, None] + (v[t[:, 2]] - v[t[:, 0]]) * b2[:, None]).astype(np.float32), np.linalg.norm(co - q, axis=1)


def relax(S, v, F, it=12):
    """Tangential smoothing on the true surface: evens out quads without losing shape."""
    e = np.unique(np.sort(np.vstack([F[:, [0, 1]], F[:, [1, 2]], F[:, [2, 3]], F[:, [3, 0]]]), axis=1), axis=0)
    deg = np.maximum(np.bincount(e.ravel(), minlength=len(v)), 1).astype(float)[:, None]
    mid = np.abs(v[:, 0]) < 1e-6
    for k in range(it):
        s = np.stack([np.bincount(e[:, 0], v[e[:, 1], c], len(v)) + np.bincount(e[:, 1], v[e[:, 0], c], len(v)) for c in range(3)], 1) / deg
        v = (v + (s - v) * .45).astype(np.float32)
        v[mid, 0] = 0
        v, n = S.project(v, 2)
        v[mid, 0] = 0
    return v, n


def clean(S, c):
    """One remesh candidate -> finished symmetric mesh plus quality numbers."""
    d = np.load(c); q, F = d["q"], d["f"]
    if not np.isfinite(q).all() or np.abs(q).max() > 50:        # some seeds blow up, and the nearest-point search never returns on them
        return log("rejected", os.path.basename(c))
    v, _ = unwarp(q)
    v = v.astype(np.float32)
    mid = v[F].mean(1); size = np.linalg.norm(v[F[:, 0]] - v[F[:, 2]], axis=1)
    torn = int((np.abs(S.eval(mid)) / np.maximum(size, 1e-4) > .22).sum())   # sagitta relative to face size
    v, F = half(v, F)                                           # left half only; the right side is its exact mirror
    g = np.cross(v[F[:, 1]] - v[F[:, 0]], v[F[:, 3]] - v[F[:, 0]])
    if (g * S.grad(v[F[:, 0]])).sum(1).mean() < 0: F = F[:, ::-1]
    nh = len(v)
    vf, Ff, mir = mirrored(v, F)
    for _ in range(2):
        vf, n = relax(S, vf, Ff, 6)
        vf[:nh] = (vf[:nh] + vf[mir[:nh]] * [-1, 1, 1]) / 2      # keep both sides identical
        vf[mir[:nh]] = vf[:nh] * [-1, 1, 1]
    vf, left = unfold(S, vf, Ff)
    vf[mir[:nh]] = vf[:nh] * [-1, 1, 1]
    bad = folded(S, vf, Ff); where = vf[Ff[bad]].mean(1) if len(bad) else np.zeros((0, 3))
    np.savez(c.replace("cand_", "fin_"), v=vf, n=n, f=Ff, nh=nh, fh=len(F), s=[left, torn, float(np.abs(S.eval(vf)).max())], where=where)


def finish(S):
    R = sorted((tuple(np.load(c)["s"]), c) for c in glob.glob(path("fin_*.npz")))
    for s, c in R[:4]: log(os.path.basename(c), "folded, torn, residual:", [round(float(x), 3) for x in s])
    d = np.load(R[0][1]); Ff = d["f"]
    e = np.sort(np.vstack([Ff[:, [0, 1]], Ff[:, [1, 2]], Ff[:, [2, 3]], Ff[:, [3, 0]]]), axis=1)
    _, cnt = np.unique(e, axis=0, return_counts=True)
    log("picked 1 of", len(R), "| faces per half", int(d["fh"]), "| edges not shared by exactly two faces:", int((cnt != 2).sum()), "| folds near", np.round(d["where"][:3], 2).tolist())
    np.savez(path("low_body.npz"), **{k: d[k] for k in ("v", "n", "f", "nh", "fh")})


def folded(S, v, F):
    n = S.grad(v[F].mean(1)); n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-9)
    lo = np.full(len(F), 1.0)
    for i in range(4):
        x = np.cross(v[F[:, (i + 1) % 4]] - v[F[:, i]], v[F[:, (i + 3) % 4]] - v[F[:, i]])
        lo = np.minimum(lo, (x * n).sum(1) / np.maximum(np.linalg.norm(x, axis=1), 1e-12))
    return np.flatnonzero(lo < .08)


def unfold(S, v, F, rounds=24):
    """Smooth the few quads that ended up folded in tight corners, together with their neighbours."""
    e = np.unique(np.sort(np.vstack([F[:, [0, 1]], F[:, [1, 2]], F[:, [2, 3]], F[:, [3, 0]]]), axis=1), axis=0)
    deg = np.maximum(np.bincount(e.ravel(), minlength=len(v)), 1)[:, None]
    avg = lambda x: np.stack([np.bincount(e[:, 0], x[e[:, 1], c], len(v)) + np.bincount(e[:, 1], x[e[:, 0], c], len(v)) for c in range(x.shape[1])], 1) / deg
    v = v.copy(); mid = v[:, 0] == 0
    for r in range(rounds):
        bad = folded(S, v, F)
        if not len(bad): break
        ring = np.zeros((len(v), 1)); ring[F[bad].ravel()] = 1
        for _ in range(1 + r // 8): ring = np.maximum(ring, avg(ring) > 0)
        ring = ring[:, 0] > 0
        for _ in range(4):
            v[ring] = (v * .3 + .7 * avg(v))[ring]
            v[mid, 0] = 0
        if r < rounds * .6:
            v[ring] = S.project(v[ring], 1, maxstep=.004)[0]
            v[mid, 0] = 0
    return v, len(folded(S, v, F))


def half(v, F):
    F = F[v[F][:, :, 0].mean(1) > 0]
    e = np.sort(np.vstack([F[:, [0, 1]], F[:, [1, 2]], F[:, [2, 3]], F[:, [3, 0]]]), axis=1)
    u, cnt = np.unique(e, axis=0, return_counts=True)
    edge = np.unique(u[cnt == 1])
    v = v.copy(); v[edge, 0] = 0
    used = np.unique(F); re = np.full(len(v), -1); re[used] = np.arange(len(used))
    v, F = v[used], re[F]
    inner = np.setdiff1d(np.arange(len(v)), re[edge])
    v[inner, 0] = np.maximum(v[inner, 0], 2e-3)
    return v, F


def rims(F, v):
    """Loops of edges that only one face has, without the one in the middle of the body. Each goes around as its faces do."""
    D = np.stack([F, np.roll(F, -1, 1)], 2).reshape(-1, 2); both = {(a, b) for a, b in D.tolist()}; nxt = {a: b for a, b in D.tolist() if (b, a) not in both and (v[a, 0] > 0 or v[b, 0] > 0)}; out = []
    while nxt:
        a, b = nxt.popitem(); loop = [a]
        while b != loop[0]: loop.append(b); b = nxt.pop(b)
        out.append(loop)
    return sorted(out, key=len)


def widen(v, F, A, B):
    """One more row of faces along the shortest way from rim A to rim B, so that both get one more edge."""
    near = [set() for _ in v]; [(near[a].add(b), near[b].add(a)) for a, b in np.stack([F, np.roll(F, -1, 1)], 2).reshape(-1, 2).tolist()]; far, back, todo, B = {a: 0.0 for a in A}, {}, [(0.0, a) for a in A], set(B)
    while True:
        l, a = heapq.heappop(todo)
        if a in B: break
        for b in near[a]:
            if l + np.linalg.norm(v[a] - v[b]) < far.get(b, 9): far[b] = l + np.linalg.norm(v[a] - v[b]); back[b] = a; heapq.heappush(todo, (far[b], b))
    way = [a]
    while way[-1] in back: way.append(back[way[-1]])
    steps = set(zip(way, way[1:])); own = {a: len(v) + i for i, a in enumerate(way)}; G = F.copy(); edges = lambda f: list(zip(f, f[1:] + f[:1]))
    for a in way:                                               # the faces on the left of the way get corners of their own
        fan = [(i, F[i].tolist()) for i in np.flatnonzero((F == a).any(1))]; left = {i for i, f in fan if steps & set(edges(f))}; grew = True
        while grew:
            line = {frozenset(e) for i, f in fan if i in left for e in edges(f) if a in e} - {frozenset(e) for e in steps}; more = {i for i, f in fan if line & {frozenset(e) for e in edges(f)}} - left; grew = bool(more); left |= more
        for i in left: G[i][F[i] == a] = own[a]
    return np.vstack([v, v[way]]), np.vstack([G, [[a, b, own[b], own[a]] for a, b in zip(way, way[1:])]])


def cover(v, F, loop):
    """A grid of faces over a rim, turned and shaped so that they are as square as can be."""
    loop = loop[::-1]; n = len(loop); assert n % 2 == 0; L = v[loop]; best = (9e9,); has = np.bincount(F.ravel(), minlength=len(v))[loop] + 2     # faces at each corner of the rim, once it is covered
    for a in range(2, n // 2 - 1):
        b = n // 2 - a; s, t = np.linspace(0, 1, a + 1)[:, None, None], np.linspace(0, 1, b + 1)[None, :, None]
        for o in range(n):
            q = np.roll(L, -o, 0); q = np.vstack([q, q[:1]]); lo, hi, up, dn = q[:a + 1][:, None], q[a + b:2 * a + b + 1][::-1][:, None], q[a:a + b + 1][None], q[2 * a + b:][::-1][None]
            P = lo * (1 - t) + hi * t + dn * (1 - s) + up * s - (q[0] * (1 - s) * (1 - t) + q[a] * s * (1 - t) + q[a + b] * s * t + q[2 * a + b] * (1 - s) * t); x, y = np.diff(P, axis=0), np.diff(P, axis=1); lx, ly = np.linalg.norm(x, axis=2), np.linalg.norm(y, axis=2)
            bad = (np.log(np.maximum(lx[:, :-1], 1e-4) / np.maximum(ly[:-1], 1e-4)) ** 2).mean() + 3 * (((x[:, :-1] * y[:-1]).sum(2) / np.maximum(lx[:, :-1] * ly[:-1], 1e-8)) ** 2).mean()
            k = has.copy(); k[[o % n, (o + a) % n, (o + a + b) % n, (o + 2 * a + b) % n]] -= 1; bad += .06 * ((k - 4) ** 2).sum() + 9 * (k < 3).sum()       # best are four
            if bad < best[0]: best = (bad, a, b, o, P)
    _, a, b, o, P = best; ids = np.full((a + 1, b + 1), -1); q = np.roll(loop, -o); ids[:, 0] = q[:a + 1]; ids[a] = q[a:a + b + 1]; ids[:, b] = q[a + b:2 * a + b + 1][::-1]; ids[0, 1:] = q[2 * a + b:][::-1][:b]; inner = ids < 0; ids[inner] = len(v) + np.arange(inner.sum())
    return np.vstack([v, P[inner]]), np.vstack([F, np.stack([ids[:-1, :-1], ids[1:, :-1], ids[1:, 1:], ids[:-1, 1:]], 2).reshape(-1, 4)])


def mend(S, deep=.01):
    """For a sculpt in which a gap was filled: cuts the walls of the gap out of retopo.npz, because they are under the skin now, and covers both ends. Nothing else moves, so there is no need to pick a new layout."""
    f = os.path.join(os.path.dirname(os.path.abspath(__file__)), "retopo.npz"); d = np.load(f); v, F = d["v"][:int(d["nh"])].astype(float), d["f"][:int(d["fh"])]; old = len(v)
    under = S.eval(v) < -deep; e = np.stack([F, np.roll(F, -1, 1)], 2).reshape(-1, 2)
    for _ in range(3): k = np.bincount(e[:, 0], under[e[:, 1]], len(v)) + np.bincount(e[:, 1], under[e[:, 0]], len(v)); under &= k > 4    # not a lone corner in some crease
    F = F[~under[F].any(1)]; A, B = rims(F, v); log(f"{under.sum()} corners were under the skin, rims of {len(A)} and {len(B)} edges are left")
    if len(A) % 2: v, F = widen(v, F, A, B)
    for loop in rims(F, v): v, F = cover(v, F, loop); log(f"covered a rim of {len(loop)} edges")
    assert not rims(F, v); e = np.unique(np.sort(np.stack([F, np.roll(F, -1, 1)], 2).reshape(-1, 2), 1), axis=0); deg = np.maximum(np.bincount(e.ravel(), minlength=len(v)), 1)[:, None]
    avg = lambda x: np.stack([np.bincount(e[:, 0], x[e[:, 1], c], len(v)) + np.bincount(e[:, 1], x[e[:, 0], c], len(v)) for c in range(x.shape[1])], 1) / deg
    w = (np.arange(len(v)) >= old).astype(float)[:, None]
    for _ in range(3): w = np.maximum(w, avg(w) ** .5 * .8)
    w[(w < .05) | (v[:, :1] <= 0)] = 0; m = w[:, 0] > 0; log(f"{m.sum()} corners may move a little")
    for k in range(100): v[m] += ((avg(v) - v) * w * .5)[m]; v[m] = S.project(v[m], 1)[0]
    used = np.unique(F); re = np.full(len(v), -1); re[used] = np.arange(len(used)); v, F = v[used].astype(np.float32), re[F]; vf, Ff, mir = mirrored(v, F); n = S.grad(vf); n /= np.linalg.norm(n, axis=1, keepdims=True); bad = folded(S, vf, Ff)
    log(f"{len(F)} faces per half, {len(bad)} folded", np.round(vf[Ff[bad]].mean(1)[:6], 2).tolist()); np.savez_compressed(f, v=vf, n=n.astype(np.float32), f=Ff.astype(np.int32), nh=len(v), fh=len(F))


def shots():
    d = np.load(path("low_body.npz"))
    ob = stage.mesh("low", d["v"], d["f"], mat=stage.clay())
    m = ob.modifiers.new("w", "WIREFRAME"); m.thickness = .003; m.use_replace = False; m.material_offset = 1
    ob.data.materials.append(stage.clay("wire", (.01, .02, .05)))
    stage.studio((0, 0, 1.5))
    for n, a, b, l in (("rt_head", (2.35, -5.75, 3.62), (0, -3.72, 3.38), 50), ("rt_body", (5.2, -3.6, 2.4), (0, -.1, 1.6), 36),
                       ("rt_tail", (7.0, 7.5, 3.4), (.4, 2.6, 1.5), 40), ("rt_feet", (2.4, -2.9, .9), (.35, -.9, .4), 50)):
        stage.camera(a, b, l); stage.render(path(n + ".png"), 1500, 950, 32)


if __name__ == "__main__":
    stage.reset()
if __name__ != "__main__": pass
elif MODE == "remesh": remesh(int(argv[2]), int(argv[3]))
elif MODE == "shots": shots()
elif MODE == "clean":
    S = shape.build()
    for c in argv[2:]: clean(S, path(c))
else: {"prep": prep, "finish": finish, "mend": mend}[MODE](shape.build())
