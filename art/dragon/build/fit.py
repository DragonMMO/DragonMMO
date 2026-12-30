"""Gives the male's mesh the shape of the hatchling or the female. blender -b -P fit.py -- workdir formdir baby|female
Landmarks that mean the same thing on both animals steer a smooth warp; the result is then pulled onto the other one's
sculpt. Every vertex keeps its number, its neighbours, its UVs and its bone weights, so the two shapes blend."""
import sys, os, time
sys.path.insert(0, os.path.dirname(__file__))
import numpy as np
import baby, forms
from field import unit, spline
V = baby.V; MX = np.array([-1.0, 1, 1])


def cast(S, o, d, r=1.3, n=140, into=False):
    """First way out of the flesh along each ray (or into it), as a point. NaN where there is none."""
    o, d = np.broadcast_arrays(np.asarray(o, float), np.asarray(d, float)); d = d / np.linalg.norm(d, axis=1, keepdims=True); t = np.linspace(0, r, n)
    f = S.eval((o[:, None] + d[:, None] * t[None, :, None]).reshape(-1, 3)).reshape(len(o), n) * (-1 if into else 1); out = (f[:, :-1] < 0) & (f[:, 1:] >= 0); j = np.argmax(out, 1)
    k = np.arange(len(o)); a, b = f[k, j], f[k, j + 1]; s = t[j] + (t[1] - t[0]) * np.where(out.any(1), -a / np.where(b - a == 0, 1, b - a), np.nan)
    return o + d * s[:, None]


def marks(M):
    """(names, points). All shapes return the same list, point for point."""
    sh = M.shape; young = sh.FORM == "Baby"; lean, bend = sh.LEAN, sh.bend; S = sh.build(); F = M.regions.fields(S); P, names = [], []
    def add(n, p): p = np.atleast_2d(np.asarray(p, float)); P.append(p); names.extend([n] * len(p))
    # trunk rings, limb rings
    for i in np.r_[2.5:20.01:.75]:
        c, n, _, t = sh.trunk(i); a = np.radians([-90, -65, -40, -18, 5, 30, 60, 90]); d = np.c_[np.cos(a), np.sin(a)[:, None] * n[None, 1:]]; add("trunk", cast(F["trunk"], c, d)); add("trunk", c)
    c, n, r, t = sh.trunk(20.0); add("tail tip", c + t * r[1])
    A, L, G = sh.ARM, sh.LEG, sh.WING
    for key, J, sf in (("fore", [A["shoulder"], A["elbow"], A["wrist"], A["paw"]], 1), ("hind", [L["hip"], L["knee"], L["hock"], L["foot"]], 1), ("wing", [G["root"], G["elbow"], G["wrist"]], 1)):
        for k, (a, b) in enumerate(zip(J[:-1], J[1:])):
            ax = unit(b - a); u = unit(np.cross(ax, V(0, .3, 1))); v = np.cross(ax, u); th = np.arange(8) * np.pi / 4
            for s in (.05, .3, .55, .8):
                if k == 0 and s < .25: continue
                if key != "wing" and k == 2 and s > .6: continue
                add(key, cast(F[key], a + (b - a) * s, np.cos(th)[:, None] * u + np.sin(th)[:, None] * v, .6)); add(key, a + (b - a) * s)
    w = G["wrist"]; th0, th1 = w + V(0, -.02, .02), w + V(.13, -.26, .045); ax = unit(th1 - th0); u = unit(np.cross(ax, V(0, 0, 1))); v = np.cross(ax, u); r = (.050, .038) if young else (.038 * lean, .028 * lean)
    for s, q in ((.55, r[0]), (1.0, r[1])): add("thumb", [th0 + (th1 - th0) * s + (u * np.cos(x) + v * np.sin(x)) * q for x in np.arange(4) * np.pi / 2])
    add("thumb", th1 + ax * r[1])
    for n, b, kk, m, t, r in sh.toe_specs():
        ax = unit(t - kk) if "dew" in n else unit((t - kk) * V(1, 1, 0)); u = unit(np.cross(ax, V(0, 0, 1))); v = np.cross(u, ax); f = (.95, .92, .80) if young else (.92, .82, .66)
        for p, q in ((kk, f[0]), (m, f[1]), (t, f[2])): add("toe", [p + u * r * q, p - u * r * q, p + v * r * q, p - v * r * q])
        add("toe", t + ax * r * f[2])
    for c, q, back in ((A["paw"], (.188, .200) if young else (.130 * lean, .150), .145 if young else .125), (L["foot"], (.200, .216) if young else (.140 * lean, .165), .160 if young else .140)):
        zb = c[2] - .137; add("sole", [c * V(1, 1, 0) + V(0, y, .013) for y in (-.05, .06)]); add("sole", [c + V(x * q[0], .02, 0) for x in (-1, 1)]); add("heel", c + V(0, back + .03, -.05))
    # ---- face, in head-local lengths
    H, jo = sh.head_pt, sh.jaw_open; lip, jaw = sh.lip_curve(), sh.jaw_curve()
    ya = np.array([-.06, .08, .235, .388, .50, .64, .76, .895, .968, .988]); yb = np.array([-.10, .06, .200, .310, .385, .455, .510, .580, .606, .619]); Y = (lambda y: np.interp(y, ya, yb)) if young else (lambda y: np.asarray(y, float))
    R = sh.head_matrix()[0] / sh.HEAD_S; zc = (lambda y: np.interp(y, [-.1, .1, .3, .45, .6], [.05, .08, .065, .02, -.02])) if young else (lambda y: np.interp(y, [0, .2, .4, .7, .93, .97], [.06, .08, .06, .04, .01, -.01]))
    e = sh.EYE_C; er = sh.EYE_R
    for y in (-.02, .06, .14, .22, .30, .39, .48, .56, .64, .72, .80, .87, .93):
        a = np.radians([90, 68, 46, 26, 8, -10]); o = bend(V(0, float(Y(y)), float(zc(Y(y))))); q = cast(F["skull"], H(o), (np.c_[np.cos(a), a * 0, np.sin(a)]) @ R.T, .75); q[np.linalg.norm(sh.head_inv(q) - e, axis=1) < 1.75 * er] = np.nan; add("skull", q)
    add("nose", cast(F["skull"], H(bend(V(0, float(Y(.88)), float(zc(Y(.90)))))), np.array([V(0, 1, .5), V(0, 1, 0), V(.5, 1, .2), V(.5, 1, -.1)]) @ R.T, .6))
    s = np.linspace(4, len(lip) - 1, 26).astype(int)
    for nm, C, op, sg in (("lip", lip, lambda p: p, 1), ("jaw", jaw, jo, -1)):
        q = C[s]
        add(nm, H(op(q * [1.0, 1, 1]))); add(nm, H(op(q * [.80, 1, 1] + [0, 0, sg * (.010 if young else .009)]))); add(nm, H(op(q * [1.05, 1, 1] + [0, 0, sg * (.034 if young else .036)])))
    pal = [(.24, -.022, .124), (.35, -.022, .112), (.45, -.026, .094), (.53, -.038, .074)] if young else [(.28, -.010, .085), (.50, -.001, .076), (.70, -.004, .064), (.84, -.018, .054)]
    add("palate", H(bend(np.array([(x * k, y, z - (0 if k == 0 else .012)) for y, z, x in pal for k in (0, .62)]))))
    flo = [(.06, -.076, .140), (.18, -.092, .152), (.30, -.104, .138), (.41, -.101, .114), (.50, -.099, .090), (.564, -.094, .056)] if young else [(.06, -.100, .115), (.22, -.112, .118), (.42, -.112, .102), (.62, -.092, .086), (.78, -.090, .068), (.90, -.082, .044)]
    add("jaw floor", H(jo(bend(np.array([(x * k, y, z) for y, z, x in flo[1:] for k in (0, .55)]), True))))
    for y in (.02, .12, .24, .38, .55, .72, .86):                    # outside of the lower jaw
        yy = float(Y(y)); a = np.radians([-12, -40, -66, -90]); o = jo(bend(V(0, yy, -.125 if not young else -.112), True)); d = jo(np.c_[np.cos(a), a * 0, np.sin(a)] + sh.JAW_HINGE) - sh.JAW_HINGE; add("jaw side", cast(F["jaw"], H(o), d @ R.T, .6))
    y0, zm = (.45, -.066) if young else (.55, -.044); xl = float(np.interp(.24 if young else .29, lip[:, 1], lip[:, 0])); q = []
    for part in (.12, .32, .5, .68, .88):                            # how deep the mouth goes, between the lips, out to the corner
        a = sh.JAW_OPEN * part; bk = jo(sh.JAW_HINGE - V(0, 1, 0), a) - sh.JAW_HINGE; q.append(cast(S, H(np.array([jo(V(k * xl, y0, zm), a) for k in (0, .35, .65, .85, 1.0)])), np.repeat((bk @ R.T)[None], 5, 0), .75, 160, True))
    add("mouth end", np.vstack(q))
    d = sh.EYE_DIR; u, v = baby.eye_axes(d, sh.LID[0]); hw, up, lo = sh.LID[1:]; W = lambda a, b, h: H(e + er * (np.outer(a, u) + np.outer(b, v) + np.outer(np.broadcast_to(h, np.shape(a)), d)))
    th = np.arange(16) * np.pi / 8; cs, sn = np.cos(th), np.sin(th); ex, ey = hw * cs, np.where(sn > 0, up * sn * np.sqrt(np.clip(1.15 - .15 * sn, 0, 2)), lo * sn)
    add("lid", W(ex, ey, .62)); add("lid", W(ex * 1.02, ey * 1.02, .34)); add("socket", W(cs * .98, sn * .98, -.02)); add("socket", W(np.zeros(1), np.zeros(1), -1.0)); add("socket", W(cs[::2] * .7, sn[::2] * .7, -.72))
    tgt = e + er * (np.outer(cs, u) * 1.42 + np.outer(sn, v) * (1.30 if young else 1.25) + d * .55); o = e - d * er * 1.5; add("round the eye", cast(S, H(np.repeat(o[None], 16, 0)), (tgt - o) @ R.T, er * 5 * sh.HEAD_S))
    nc, nr, nf = (V(.068, .590, .026), V(.018, .020, .0115), V(.40, 1, .45)) if young else (V(.082, .905, .066), V(.026, .031, .0165), V(.30, 1, .45)); nc = bend(nc); fw = unit(nf); rt = unit(np.cross(fw, V(0, 0, 1))); uu = np.cross(rt, fw)
    add("nostril", H(np.array([nc + fw * nr[1] * a + uu * nr[2] * b for a, b in ((1, 0), (-1, 0), (0, 1), (0, -1), (.7, .7), (-.7, .7), (.7, -.7), (-.7, -.7))]))); add("nostril", H(nc - rt * nr[0] if rt[0] > 0 else nc + rt * nr[0]))
    for (a, b, r) in (((.106, .060, .222), (.112, .036, .246), .050), ((.186, .015, .100), (.208, -.020, .106), .034), ((.178, .020, -.004), (.198, -.010, -.010), .028)) if young else (((.094, .150, .180), (.114, .035, .236), .054), ((.140, .070, .090), (.182, -.015, .106), .034), ((.150, .060, -.010), (.190, -.005, -.025), .028)):
        a, b = bend(V(*a)), bend(V(*b)); r = r * sh.BOSS; ax = unit(V(.25, -.3, 1)) if r > .045 * sh.BOSS else unit(b - a); u = unit(np.cross(ax, V(0, 1, .2))); v = np.cross(ax, u); add("horn base", H(np.array([b + ax * r] + [b + (u * np.cos(x) + v * np.sin(x)) * r for x in np.arange(6) * np.pi / 3])))
    return names, np.vstack(P), S


def warp(a, b, p, lam=2e-4):
    """Smoothest displacement (kernel r) that carries landmarks a onto b."""
    A = np.vstack([a, a * MX]); D = np.vstack([b - a, (b - a) * MX]); n = len(A); K = np.linalg.norm(A[:, None] - A[None], axis=2) - lam * np.eye(n) * n / 100
    Q = np.c_[np.ones(n), A]; M = np.block([[K, Q], [Q.T, np.zeros((4, 4))]]); x = np.linalg.solve(M, np.vstack([D, np.zeros((4, 3))]))
    out = np.empty_like(p)
    for i in range(0, len(p), 4000): q = p[i:i + 4000]; out[i:i + 4000] = q + np.linalg.norm(q[:, None] - A[None], axis=2) @ x[:n] + np.c_[np.ones(len(q)), q] @ x[n:]
    return out


def edges(F): return np.unique(np.sort(np.stack([F, np.roll(F, -1, 1)], 2).reshape(-1, 2), 1), axis=0)


def spread(x, e, n, it, k=.5):
    """Laplacian smoothing of any per-vertex quantity."""
    deg = np.maximum(np.bincount(e.ravel(), minlength=n), 1)[:, None]
    for _ in range(it): s = np.zeros_like(x); np.add.at(s, e[:, 0], x[e[:, 1]]); np.add.at(s, e[:, 1], x[e[:, 0]]); x = (1 - k) * x + k * s / deg
    return x


def eye_rim(B, S, v, e):
    """Finds the closed run of edges nearest to the edge of the eye opening and lays it exactly on that edge."""
    sh = B.shape; u, w = baby.eye_axes(sh.EYE_DIR, sh.LID[0]); r = sh.EYE_R; h = sh.head_inv(v); q = h - sh.EYE_C; a, b, c = q @ u / r, q @ w / r, q @ sh.EYE_DIR / r
    th = np.linspace(-np.pi, np.pi, 721); hw, up, lo = sh.LID[1:]
    def edge(t):
        t = np.asarray(t); k = np.linspace(0, 2 * np.pi, 1441); x = np.cos(k); y = np.where(np.sin(k) > 0, up, lo) * np.abs(np.sin(k)) ** .9 * np.sign(np.sin(k)); o = np.argsort(np.arctan2(y, x * hw)); rho = np.hypot(x * hw, y); return np.interp(t, np.arctan2(y, x * hw)[o], rho[o], period=2 * np.pi)
    R = sh.head_matrix()[0] / sh.HEAD_S; rho = edge(th); o = sh.EYE_C + r * (np.outer(np.cos(th) * rho * 1.05, u) + np.outer(np.sin(th) * rho * 1.05, w) + 2.2 * sh.EYE_DIR); p = cast(S, sh.head_pt(o), np.repeat(-(R @ sh.EYE_DIR)[None], len(th), 0), r * 3 * sh.HEAD_S, 160, True)
    top = (sh.head_inv(p) - sh.EYE_C) @ sh.EYE_DIR / r; top = np.where(np.isfinite(top), top, np.nanmedian(top)); k = 25; top = np.convolve(np.r_[top[-k - 1:-1], top, top[1:k + 1]], np.ones(2 * k + 1) / (2 * k + 1), "valid") - .03
    ang = np.arctan2(b, a); line = lambda t: np.stack([edge(t) * np.cos(t), edge(t) * np.sin(t), np.interp(t, th, top)], -1); P = np.stack([a, b, c], 1); near = np.linalg.norm(P - line(ang), axis=1); ok = near < .55
    import heapq
    N = {}
    for i, j in e[ok[e].all(1)]: N.setdefault(i, []).append(j); N.setdefault(j, []).append(i)
    best = None
    for s0 in [i for i in N if abs(ang[i]) < .5 and near[i] < .25]:         # shortest way once round
        D, Q, prev = {(s0, 0): 0.0}, [(0.0, s0, 0)], {}
        while Q:
            x, i, k = heapq.heappop(Q)
            if (i, k) == (s0, 1): break
            if x > D.get((i, k), 1e9) or (best and x > best[0]): continue
            for j in N[i]:
                t = ang[j] - ang[i]; kk = k + (1 if t < -np.pi else -1 if t > np.pi else 0)
                if not 0 <= kk <= 1: continue
                y = x + np.linalg.norm(P[j] - P[i]) * (.05 + 8 * (near[i] ** 2 + near[j] ** 2) / 2) + .002
                if y < D.get((j, kk), 1e9): D[(j, kk)] = y; prev[(j, kk)] = (i, k); heapq.heappush(Q, (y, j, kk))
        if (s0, 1) in D and (best is None or D[(s0, 1)] < best[0]):
            k, L = (s0, 1), []
            while k != (s0, 0): L.append(k[0]); k = prev[k]
            best = (D[(s0, 1)], L)
    L = np.array(best[1]); t = np.unwrap(ang[L]); g = np.linspace(t[0], t[0] + np.sign(t[-1] - t[0]) * 2 * np.pi, len(L) + 1)[:-1]; t = .35 * t + .65 * (g + (t - g).mean()); t = (t + np.pi) % (2 * np.pi) - np.pi; q = line(t)
    v = v.copy(); v[L] = sh.head_pt(sh.EYE_C + r * (q[:, [0]] * u + q[:, [1]] * w + q[:, [2]] * sh.EYE_DIR)); print("eye rim:", len(L), "vertices moved by at most %.0f mm" % (1e3 * sh.HEAD_S * r * near[L].max())); return v, L


def quality(v, F, S=None):
    q = v[F]; n = np.cross(q[:, 2] - q[:, 0], q[:, 3] - q[:, 1]); a = np.linalg.norm(n, axis=1); n = n / np.maximum(a, 1e-12)[:, None]; tw = []
    for i in range(4): c = np.cross(q[:, (i + 1) % 4] - q[:, i], q[:, (i + 3) % 4] - q[:, i]); tw.append((c * n).sum(1) / np.maximum(np.linalg.norm(c, axis=1), 1e-12))
    g = None if S is None else S.grad(q.mean(1)); return n, np.min(tw, 0), (None if g is None else (n * g / np.maximum(np.linalg.norm(g, axis=1, keepdims=True), 1e-9)).sum(1))


def hard_parts(M):
    P = [p for p in M.parts.all_parts() if not p[0].endswith(".R")]
    for n, rows, _ in M.wings.tip_claws(): P.append((n + ".L", M.parts.loft(rows, 6, 4), n, "claw"))
    return [p[0] for p in P], np.vstack([p[1]["v"] for p in P]), np.vstack([p[1]["f"] + o for p, o in zip(P, np.cumsum([0] + [len(p[1]["v"]) for p in P]))])


def skin(A, B, d):
    na, pa, Sa = marks(A); nb, pb, Sb = marks(B); assert na == nb
    ok = np.isfinite(pa).all(1) & np.isfinite(pb).all(1); names = np.array(na); print("landmarks", len(ok), "used", ok.sum(), "| lost", {k: int((~ok & (names == k)).sum()) for k in np.unique(names[~ok])})
    pa, pb = pa[ok], pb[ok]; near = np.linalg.norm(pa[:, None] - pa[None], axis=2) + 9 * np.tri(len(pa)); keep = near.min(0) > .004; pa, pb = pa[keep], pb[keep]
    v0 = d["v"].astype(float); F = np.vstack([d["body_f"], d["head_f"]]); mid = v0[:, 0] == 0; e = edges(F); used = np.unique(F)
    def fix(x): x = x.copy(); x[mid, 0] = 0; x[~mid, 0] = np.maximum(x[~mid, 0], 1e-4); return x
    v = fix(warp(pa, pb, v0)); print("warp: median gap to the sculpt %.1f mm, p99 %.1f mm" % tuple(1e3 * np.percentile(np.abs(Sb.eval(v[used])), [50, 99])))
    # settle: slide along the surface so the displacement stays smooth, and return to the sculpt after each step
    m = np.r_[np.arange(len(v0)), np.arange(len(v0))]                       # midline neighbours mirror each other
    for it in range(14):
        k = max(0, 1 - it / 10); u = spread(v - v0, e, len(v), 2, .35 + .25 * k); v = fix(v0 + u); v[used] = Sb.project(v[used], 3, maxstep=.05)[0]; v = fix(v)
    # tuck in what still folds
    for it in range(40):
        n, tw, al = quality(v, F, Sb); bad = np.flatnonzero((tw < .12) | (al < .15))
        if not len(bad): break
        z = np.zeros((len(v), 1)); z[F[bad].ravel()] = 1; z = np.clip(spread(z, e, len(v), 3) * 3, 0, 1); s = spread(v, e, len(v), 2, .5); v = fix(v + (s - v) * z); w = z[:, 0] > 0; v[w] += (Sb.project(v[w], 2, maxstep=.02)[0] - v[w]) * (1 if it < 20 else .4); v = fix(v)
    # a clean edge to the eyelids, and no kinks on the forehead
    young = B.shape.FORM == "Baby"; v, rim = eye_rim(B, Sb, v, e) if young else (v, np.zeros(0, int)); h = B.shape.head_inv(v); ed = np.linalg.norm(h - B.shape.EYE_C, axis=1) / B.shape.EYE_R; lid = (ed < 1.9); lid[rim] = False
    for it in range(16 if young else 0):                                 # her eyes are close enough to his to follow the landmarks
        s = spread(v, e, len(v), 1, .5); v[lid] += .5 * (s - v)[lid]; v[lid] = Sb.project(v[lid], 2, maxstep=.02)[0]; v = fix(v)
    z = np.clip((h[:, 2] - .02) / .06, 0, 1) * np.clip((ed - 1.4) / .6, 0, 1) * np.clip((h[:, 1] - .05) / .20, 0, 1) * np.clip((.62 - h[:, 1]) / .06, 0, 1)
    for it in range(24 if young else 0): v = fix(v + (spread(v, e, len(v), 1, .5 if it % 2 == 0 else -.53) - v) * z[:, None])   # smooths without shrinking
    for it in range(30):                                                   # last few, hidden in creases: just smooth them
        n, tw, al = quality(v, F, Sb); bad = np.flatnonzero((tw < .05) | (al < 0)); bad = bad[~np.isin(F[bad], rim).any(1)]
        if not len(bad): break
        z = np.zeros((len(v), 1)); z[F[bad].ravel()] = 1; z = np.clip(spread(z, e, len(v), 2) * 2, 0, 1); z[rim] = 0; v = fix(v + (spread(v, e, len(v), 2, .5) - v) * z)
    from model import wing_hand; v = fix(wing_hand(Sb, v, F))                 # smoothing pulled the thumb back from its claw
    n, tw, al = quality(v, F, Sb); _, t0, a0 = quality(v0, F, Sa)
    print("skin: folded or inside-out faces %d (adult %d), narrow corners %d (adult %d), off the sculpt by p99 %.1f mm, max %.1f mm" % (((tw < 0) | (al < 0)).sum(), ((t0 < 0) | (a0 < 0)).sum(), (tw < .12).sum(), (t0 < .12).sum(), *(1e3 * np.percentile(np.abs(Sb.eval(v[used])), [99, 100]))))
    r = np.linalg.norm(v[e[:, 0]] - v[e[:, 1]], axis=1) / np.linalg.norm(v0[e[:, 0]] - v0[e[:, 1]], axis=1); print("edge length against the adult: p1 %.2f, median %.2f, p99 %.2f, max %.2f" % tuple(np.percentile(r, [1, 50, 99, 100])))
    return v, F, (tw < 0) | (al < 0)


if __name__ == "__main__":
    W, O, form = sys.argv[sys.argv.index("--") + 1:][:3]; t0 = time.time(); os.makedirs(O, exist_ok=True); A, B = forms.load("male"), forms.load(form); d = dict(np.load(os.path.join(W, "model.npz")))
    v, F, bad = skin(A, B, d); wa, wb = A.wings.build(), B.wings.build(); assert (wa["f"] == wb["f"]).all() and np.allclose(wa["v"], d["wing_v"], atol=1e-5)
    (na, ha, fa), (nb, hb, fb) = hard_parts(A), hard_parts(B); assert na == nb and (fa == fb).all() and (fa == d["hard_f"]).all() and np.allclose(ha, d["hard_v"], atol=1e-4), "hard parts differ"
    d.update(v=v.astype(np.float32), wing_v=wb["v"], hard_v=hb, tongue_v=B.parts.tongue()["v"]); np.savez(os.path.join(O, "model.npz"), **d); np.save(os.path.join(O, "bad.npy"), bad); print("saved", round(time.time() - t0, 1), "s")
