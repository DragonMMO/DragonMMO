"""Stage 4: texture baking. blender -b -P bake.py -- workdir outdir set res [formdir Baby|Female]       set: body head wing hard eye
With formdir it paints the hatchling or the female: the same scales in the same places, on their own surface.
Works texel by texel: rasterise the UVs, snap each texel to the true sculpted surface, evaluate the detail there and
write the difference to the low-poly surface as a tangent-space normal map (OpenGL, +Y up)."""
import sys, os, time, ctypes
sys.path.insert(0, os.path.dirname(__file__))
import bpy
import numpy as np
import stage, shape, detail, parts, wings, forms
from field import kernel, ptr, f32
from retopo_util import mirrored
from model import *  # noqa: geometry helpers

argv = sys.argv[sys.argv.index("--") + 1:]
N = ctypes.c_size_t


def save(path, img, bits="8"):
    """img (h, w, 1|3), values already in the file's encoding; row 0 is the bottom."""
    h, w = img.shape[:2]
    px = np.ones((h, w, 4), np.float32); px[..., :3] = img
    im = bpy.data.images.new("t", w, h, alpha=False, float_buffer=False); im.colorspace_settings.name = "Non-Color"
    im.pixels.foreach_set(px.ravel()); im.filepath_raw = path; im.file_format = "PNG"; im.save(); bpy.data.images.remove(im)


def low_normals(v, F):
    n = np.zeros((len(v), 3))
    for i in range(4):
        a, b, c = v[F[:, i]], v[F[:, (i + 1) % 4]], v[F[:, (i + 3) % 4]]
        e, g = b - a, c - a
        cr = np.cross(e, g); l = np.linalg.norm(cr, axis=1); ang = np.arctan2(l, (e * g).sum(1))
        cr = cr / np.maximum(l, 1e-12)[:, None] * ang[:, None]
        for k in range(3): n[:, k] += np.bincount(F[:, i], cr[:, k], len(v))
    return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)


def tangents(v, F, uv, vn):
    """Per-corner tangent and sign from Blender's own MikkTSpace, with the given vertex normals."""
    ob = stage.mesh("t", v, F); me = ob.data
    assert len(me.polygons) == len(F)
    l = me.uv_layers.new(name="UVMap"); l.uv.foreach_set("vector", f32(uv).ravel())
    me.normals_split_custom_set_from_vertices(vn.tolist())
    me.calc_tangents(uvmap="UVMap")
    t = np.empty(len(me.loops) * 3, np.float32); s = np.empty(len(me.loops), np.float32); n = np.empty(len(me.loops) * 3, np.float32)
    me.loops.foreach_get("tangent", t); me.loops.foreach_get("bitangent_sign", s); me.loops.foreach_get("normal", n)
    return t.reshape(-1, 3), s, n.reshape(-1, 3)


class Map:
    """Rasterised chart set with per-corner attribute interpolation."""
    def __init__(self, F, uv, res):
        c = np.arange(F.size).reshape(-1, 4)
        self.corner = np.vstack([c[:, [0, 1, 2]], c[:, [0, 2, 3]]])
        self.face = np.r_[np.arange(len(F)), np.arange(len(F))]
        t = f32(uv[self.corner]); idm = np.empty(res * res, np.int32); b = np.empty(res * res * 2, np.float32)
        kernel().raster(ptr(t), N(len(t)), N(res), ptr(idm, ctypes.c_int32), ptr(b))
        self.res = res; self.at = np.flatnonzero(idm >= 0); self.tri = idm[self.at]; b = b.reshape(-1, 2)[self.at]
        self.w = np.c_[1 - b.sum(1), b]

    def corners(self, a):
        q = a[self.corner[self.tri]]
        return (q * self.w.reshape(-1, 3, *([1] * (q.ndim - 2)))).sum(1)

    def full(self, a, fill=0.0):
        a = np.asarray(a, np.float32); o = np.full((self.res * self.res,) + a.shape[1:], fill, np.float32); o[self.at] = a
        return o.reshape(self.res, self.res, *a.shape[1:])

    def finish(self, a, pad):
        """Image with chart borders bled outwards."""
        a = np.asarray(a, np.float32); a = a[:, None] if a.ndim == 1 else a
        m = np.zeros(self.res * self.res, np.uint8); m[self.at] = 1
        o = np.ascontiguousarray(self.full(a))
        kernel().dilate(ptr(o), ptr(m, ctypes.c_uint8), N(self.res), N(a.shape[1]), N(pad))
        hole = m.reshape(self.res, self.res) == 0
        o[hole] = a.mean(0)
        return o

    def gradient(self, P, h):
        """Surface gradient of h from texture-space differences (one-sided at chart borders)."""
        R = self.res; ok = np.zeros((R, R), bool); ok.reshape(-1)[self.at] = True
        I, H = self.full(P), self.full(h); y, x = np.divmod(self.at, R)
        def diff(dy, dx):
            y1, x1, y0, x0 = np.clip(y + dy, 0, R - 1), np.clip(x + dx, 0, R - 1), np.clip(y - dy, 0, R - 1), np.clip(x - dx, 0, R - 1)
            a, b = ok[y1, x1], ok[y0, x0]
            p1, p0 = np.where(a[:, None], I[y1, x1], P), np.where(b[:, None], I[y0, x0], P)
            h1, h0 = np.where(a, H[y1, x1], h), np.where(b, H[y0, x0], h)
            d, e = p1 - p0, h1 - h0
            bad = np.linalg.norm(d, axis=1) > 30 * self.step; d[bad] = 0; e[bad] = 0
            return d, e
        ln = np.linalg.norm(np.diff(I[R // 2 - 200:R // 2 + 200], axis=1), axis=2); both = ok[R // 2 - 200:R // 2 + 200]; both = both[:, 1:] & both[:, :-1]
        self.step = float(np.median(ln[both])) if both.any() else .002
        (du, hu), (dv, hv) = diff(0, 1), diff(1, 0)
        a, b, c = (du * du).sum(1), (du * dv).sum(1), (dv * dv).sum(1)
        det = a * c - b * b; good = det > 1e-3 * a * c + 1e-24
        det = np.where(good, det, 1)
        g = ((c * hu - b * hv) / det)[:, None] * du + ((a * hv - b * hu) / det)[:, None] * dv
        g[~good] = 0
        l = np.linalg.norm(g, axis=1, keepdims=True)
        return g * np.minimum(1, 1.6 / np.maximum(l, 1e-9))


def encode(n, T, sgn, Nl):
    B = np.cross(Nl, T) * sgn[:, None]
    q = np.stack([(n * T).sum(1), (n * B).sum(1), (n * Nl).sum(1)], 1)
    q[:, 2] = np.maximum(q[:, 2], .08)
    q /= np.linalg.norm(q, axis=1, keepdims=True)
    return q * .5 + .5


def onto(name, b, v0, F, uv, M):
    """Position, normal, tangent frame and local stretch of every texel on the other form."""
    if name in ("body", "head"):
        v = b["v"].astype(float); fv, ff, _ = mirrored(v, np.vstack([b["body_f"], b["head_f"]])); vn = low_normals(fv.astype(float), ff)[:len(v)]
        if name == "head": v = np.vstack([v, b["tongue_v"]]); vn = np.vstack([vn, low_normals(b["tongue_v"], b["tongue_f"])])
    else: v = b[name + "_v"].astype(float); vn = low_normals(v, F)
    T, sg, Nl = tangents(v, F, uv, vn); nl = M.corners(Nl); nl /= np.linalg.norm(nl, axis=1, keepdims=True)
    area = lambda x: np.linalg.norm(np.cross(x[F[:, 2]] - x[F[:, 0]], x[F[:, 3]] - x[F[:, 1]]), axis=1); k = np.sqrt(area(v) / np.maximum(area(v0.astype(float)), 1e-12)); q = np.zeros(len(v)); c = np.zeros(len(v))
    for i in range(4): np.add.at(q, F[:, i], k); np.add.at(c, F[:, i], 1)
    return M.corners(v[F].reshape(-1, 3)), nl, nl, M.corners(T), np.sign(M.corners(sg)), np.clip(M.corners((q / np.maximum(c, 1))[F].ravel()), .3, 2.2)


def main():
    W, OUT, name, res = argv[0], argv[1], argv[2], int(argv[3]); form = argv[5] if len(argv) > 5 else ""; O = argv[4] if form else W
    stage.reset(); os.makedirs(OUT, exist_ok=True)
    path = lambda s: os.path.join(OUT, f"T_Dragon{form}_{name.capitalize()}_{s}.png")
    if name == "eye":
        save(path("BaseColor"), detail.eye(res, form)); log("eye done"); return
    d = np.load(os.path.join(W, "model.npz")); S = shape.build() if name in ("body", "head") else None
    v = d["v"]; pad = max(8, res // 128); trans = None
    if name in ("body", "head"):
        lb = np.load(os.path.join(W, "low_body.npz")); vn = low_normals(lb["v"], lb["f"])[:len(v)]
        F, uv = d[name + "_f"], d[name + "_uv"]
        if name == "head":                                      # the tongue lives on the head texture
            nt = len(F); vt, ft, ut = d["tongue_v"], d["tongue_f"], d["tongue_uv"]
            tn = low_normals(vt, ft); F = np.vstack([F, ft + len(v)]); uv = np.vstack([uv, ut]); vn = np.vstack([vn, tn]); v = np.vstack([v, vt])
        T, sg, Nl = tangents(v, F, uv, vn); M = Map(F, uv, res)
        P = M.corners(v[F].reshape(-1, 3)); nl = M.corners(Nl); tl = M.corners(T); sl = np.sign(M.corners(sg)); nl /= np.linalg.norm(nl, axis=1, keepdims=True)
        log(name, "texels", len(P), "of", res * res)
        skin = np.ones(len(P), bool)
        if name == "head": skin = M.face[M.tri] < nt
        p, n = P.copy(), nl.copy()
        p[skin], n[skin] = S.project(P[skin], 2, maxstep=.03)
        off = np.linalg.norm(p - P, axis=1); lost = skin & ((off > .06) | ((n * nl).sum(1) < .15)); p[lost], n[lost] = P[lost], nl[lost]
        log("snapped to sculpt, median offset mm", round(1e3 * float(np.median(off)), 2), "kept low-poly surface on", f"{lost.mean():.2%}")
        sf = os.path.join(W, "seeds.npz")
        if os.path.exists(sf): sd = dict(np.load(sf))
        else: sd = detail.seeds(S, d["v"], np.vstack([d["body_f"], d["head_f"]])); np.savez(sf, **sd)
        log("scales", len(sd["p"]))
        h = np.zeros(len(P)); c = np.zeros((len(P), 3)); ro = np.zeros(len(P))
        h[skin], c[skin], ro[skin] = detail.body(S, p[skin], n[skin], sd, form)
        if (~skin).any():
            q = np.vstack([np.zeros((nt * 4, 2)), d["tongue_t"]]); h[~skin], c[~skin], ro[~skin] = detail.tongue(P[~skin], M.corners(q)[~skin], form)
    elif name == "wing":
        v, F, uv = d["wing_v"], d["wing_f"], d["wing_uv"]; w = wings.build(); vn = low_normals(v, F)
        T, sg, Nl = tangents(v, F, uv, vn); M = Map(F, uv, res)
        P = M.corners(v[F].reshape(-1, 3)); n = M.corners(Nl); n /= np.linalg.norm(n, axis=1, keepdims=True); nl = n; tl = M.corners(T); sl = np.sign(M.corners(sg)); p = P
        log("wing texels", len(P))
        h, c, ro, trans = detail.wing(P, n, None, M.corners(w["info"]["v"][F].ravel()), (d["wing_side"][M.face[M.tri]] == 0).astype(float), form)
    else:
        v, F, uv = d["hard_v"], d["hard_f"], d["hard_uv"]; vn = low_normals(v, F)
        T, sg, Nl = tangents(v, F, uv, vn); M = Map(F, uv, res)
        P = M.corners(v[F].reshape(-1, 3)); n = M.corners(Nl); n /= np.linalg.norm(n, axis=1, keepdims=True); nl = n; tl = M.corners(T); sl = np.sign(M.corners(sg)); p = P
        h, c, ro = detail.hard(P, M.corners(d["hard_t"]), d["hard_id"][M.face[M.tri]], list(d["hard_name"]), list(d["hard_mat"]), form)
    if form:                                                    # move to the other surface; relief grows with the skin that carries it
        p, n, nl, tl, sl, k = onto(name, np.load(os.path.join(O, "model.npz")), v, F, uv, M); h = h * k * (.62 if form == "Baby" else .92)
        if form == "Female" and S is not None:                  # her folds and creases, finer than the mesh. The hatchling has none
            p, n = p.copy(), n.copy(); a, b = forms.load("female").shape.build().project(p[skin], 2, maxstep=.03); ok = (np.linalg.norm(a - p[skin], axis=1) < .06) & ((b * nl[skin]).sum(1) > .15); i = np.flatnonzero(skin)[ok]; p[i], n[i] = a[ok], b[ok]; log("snapped to her sculpt", f"{ok.mean():.2%}")
    log("detail evaluated, height range mm", np.round(1e3 * np.percentile(h, [1, 99]), 1))
    g = M.gradient(p, h); nn = n - g; nn /= np.linalg.norm(nn, axis=1, keepdims=True)
    tl /= np.maximum(np.linalg.norm(tl, axis=1, keepdims=True), 1e-9)
    save(path("Normal"), M.finish(encode(nn, tl, sl, nl), pad))
    af = os.path.join(O, f"ao_{name}.npy"); ao = np.ones(len(P))
    if os.path.exists(af):
        A = np.load(af); k = A.shape[0] / res; y, x = np.divmod(M.at, res); fy, fx = (y + .5) * k - .5, (x + .5) * k - .5
        y0, x0 = np.clip(fy.astype(int), 0, A.shape[0] - 2), np.clip(fx.astype(int), 0, A.shape[0] - 2); ty, tx = np.clip(fy - y0, 0, 1), np.clip(fx - x0, 0, 1)
        ao = (A[y0, x0] * (1 - tx) + A[y0, x0 + 1] * tx) * (1 - ty) + (A[y0 + 1, x0] * (1 - tx) + A[y0 + 1, x0 + 1] * tx) * ty
    H = M.full(h); r = max(2, int(round(.012 / max(M.step, 1e-5)))) if name != "wing" else 6   # cavity: height against its blurred self
    r = min(r, 24); cnt = M.full(np.ones(len(h)))
    def box(q, ax):
        c = np.cumsum(np.pad(q, [(r + 1, r) if k == ax else (0, 0) for k in (0, 1)], mode="edge"), ax, dtype=np.float64)
        n = q.shape[ax]; return (np.take(c, np.arange(2 * r + 1, 2 * r + 1 + n), ax) - np.take(c, np.arange(n), ax)) / (2 * r + 1)
    blur = lambda q: box(box(q, 0), 1)
    avg = (blur(H) / np.maximum(blur(cnt), 1e-3)).reshape(-1)[M.at]; sc = np.percentile(np.abs(h - avg), 95) + 1e-9
    cav = np.clip(1 + .30 * np.clip((h - avg) / sc, -1.4, .3), .4, 1)
    ao = np.clip(ao, 0, 1)
    if form == "Baby" and name == "head":                       # its lids touch the ball, and what they hide there comes to light as it grows
        far = lambda sh, q: np.linalg.norm(sh.head_inv(q) - sh.EYE_C, axis=1) / sh.EYE_R; b = forms.load("baby").shape; ao = np.maximum(ao, .62 * np.maximum(detail.ss(2.3, 1.7, far(shape, P)), detail.ss(1.6, 1.3, far(b, p))))
    c = c * (.45 + .55 * ao)[:, None] ** .8
    save(path("BaseColor"), M.finish(np.clip(c, 0, 1), pad))
    save(path("ORM"), M.finish(np.stack([np.clip(ao * cav, 0, 1), ro, np.zeros(len(ro))], 1), pad))
    if trans is not None: save(path("Transmission"), np.repeat(M.finish(trans, pad), 3, 2))
    log(name, "saved")


if __name__ == "__main__":
    main()
