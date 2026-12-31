"""Paints one form. bake.py -- workdir outdir Ewe|Ram|Lamb res
As for the dragon, texel by texel: rasterise the UVs, snap each texel to the sculpt, ask detail.py for height, colour and roughness
there, and write the difference to the low-poly surface as a tangent-space normal map (OpenGL, green up)."""
import hashlib, os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *  # noqa: F403
import bpy, stage, shape, detail
from retopo_util import mirrored

t0 = time.time(); log = lambda *a: print(f"[{time.time() - t0:5.1f}s]", *a, flush=True)


def save(path, img):
    """Values as they go into the file; row 0 is the bottom."""
    h, w = img.shape[:2]; px = np.ones((h, w, 4), np.float32); px[..., :3] = img; im = bpy.data.images.new("t", w, h, alpha=False, float_buffer=False); im.colorspace_settings.name = "Non-Color"; im.pixels.foreach_set(px.ravel()); im.filepath_raw = path; im.file_format = "PNG"; im.save(); bpy.data.images.remove(im)


def low_normals(v, F):
    """Normals per vertex, weighted by angle."""
    n = np.zeros((len(v), 3))
    for i in range(4):
        a, b, c = v[F[:, i]], v[F[:, (i + 1) % 4]], v[F[:, (i + 3) % 4]]; e, g = b - a, c - a; x = np.cross(e, g); l = np.linalg.norm(x, axis=1); x = x / np.maximum(l, 1e-12)[:, None] * np.arctan2(l, (e * g).sum(1))[:, None]
        for k in range(3): n[:, k] += np.bincount(F[:, i], x[:, k], len(v))
    return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)


def normals(d, form):
    """For the left half, as the whole sheep has them."""
    v, F, nb = d[form].astype(float), d["f"], int(d["nbody"]); vn = low_normals(v, F); b = v[:nb].copy(); b[d["mid"], 0] = 0; vf, Ff, _ = mirrored(b.astype(np.float32), F[d["part"] == 0]); vn[:nb] = low_normals(vf.astype(float), Ff)[:nb]; return vn


def tangents(v, F, uv, vn):
    ob = stage.mesh("t", v, F); me = ob.data; assert len(me.polygons) == len(F); l = me.uv_layers.new(name="UVMap"); l.uv.foreach_set("vector", f32(uv).ravel()); me.normals_split_custom_set_from_vertices(vn.tolist()); me.calc_tangents(uvmap="UVMap")
    t, s, n = np.empty(len(me.loops) * 3, np.float32), np.empty(len(me.loops), np.float32), np.empty(len(me.loops) * 3, np.float32); me.loops.foreach_get("tangent", t); me.loops.foreach_get("bitangent_sign", s); me.loops.foreach_get("normal", n); bpy.data.objects.remove(ob); return t.reshape(-1, 3), s, n.reshape(-1, 3)


class Map:
    """The rasterised charts, with values interpolated between corners."""
    def __init__(self, F, uv, res):
        c = np.arange(F.size).reshape(-1, 4); self.corner = np.vstack([c[:, [0, 1, 2]], c[:, [0, 2, 3]]]); self.face = np.r_[np.arange(len(F)), np.arange(len(F))]; t = f32(uv[self.corner]); idm = np.empty(res * res, np.int32); b = np.empty(res * res * 2, np.float32)
        kernel().raster(ptr(t), N(len(t)), N(res), ptr(idm, ctypes.c_int32), ptr(b)); self.res = res; self.at = np.flatnonzero(idm >= 0); self.tri = idm[self.at]; b = b.reshape(-1, 2)[self.at]; self.w = np.c_[1 - b.sum(1), b]

    def corners(self, a): q = a[self.corner[self.tri]]; return (q * self.w.reshape(-1, 3, *([1] * (q.ndim - 2)))).sum(1)
    def full(self, a): a = np.asarray(a, np.float32); o = np.zeros((self.res * self.res,) + a.shape[1:], np.float32); o[self.at] = a; return o.reshape(self.res, self.res, *a.shape[1:])

    def finish(self, a, pad):
        """Image with the borders of the charts bled outwards."""
        a = np.asarray(a, np.float32); m = np.zeros(self.res * self.res, np.uint8); m[self.at] = 1; o = np.ascontiguousarray(self.full(a)); kernel().dilate(ptr(o), ptr(m, ctypes.c_uint8), N(self.res), N(a.shape[1]), N(pad)); o[m.reshape(self.res, self.res) == 0] = a.mean(0); return o

    def gradient(self, P, h, chart):
        """Slope of h along the surface, from neighbouring texels of the same chart."""
        R = self.res; C = np.full(R * R, -1); C[self.at] = chart; C = C.reshape(R, R); I, H = self.full(P), self.full(h); y, x = np.divmod(self.at, R)
        def diff(dy, dx):
            y1, x1, y0, x0 = np.clip(y + dy, 0, R - 1), np.clip(x + dx, 0, R - 1), np.clip(y - dy, 0, R - 1), np.clip(x - dx, 0, R - 1); a, b = C[y1, x1] == chart, C[y0, x0] == chart
            return np.where(a[:, None], I[y1, x1], P) - np.where(b[:, None], I[y0, x0], P), np.where(a, H[y1, x1], h) - np.where(b, H[y0, x0], h)
        (du, hu), (dv, hv) = diff(0, 1), diff(1, 0); l = np.r_[np.linalg.norm(du, axis=1), np.linalg.norm(dv, axis=1)]; lim = 12 * np.median(l)
        for q, k in ((du, hu), (dv, hv)): bad = np.linalg.norm(q, axis=1) > lim; q[bad] = 0; k[bad] = 0
        a, b, c = (du * du).sum(1), (du * dv).sum(1), (dv * dv).sum(1); det = a * c - b * b; ok = det > 1e-3 * a * c + 1e-26; det = np.where(ok, det, 1); g = ((c * hu - b * hv) / det)[:, None] * du + ((a * hv - b * hu) / det)[:, None] * dv; g[~ok] = 0
        l = np.linalg.norm(g, axis=1, keepdims=True); return g * np.minimum(1, 1.8 / np.maximum(l, 1e-9))


def occlusion(d, form, res, z):
    """Ambient occlusion of the left half, with the right half standing by."""
    sc = bpy.context.scene; sc.cycles.use_denoising = False; sc.cycles.samples = 128; w = bpy.data.worlds.new("w"); sc.world = w; w.light_settings.distance = .16 * z; v, F = d[form], d["f"]
    m = bpy.data.materials.new("ao"); m.use_nodes = True; nd = m.node_tree.nodes.new("ShaderNodeTexImage"); im = bpy.data.images.new("ao", res, res, float_buffer=True, is_data=True); nd.image = im; m.node_tree.nodes.active = nd
    ob = stage.mesh("left", v, F, mat=m); l = ob.data.uv_layers.new(name="UVMap"); l.uv.foreach_set("vector", d["uv"].ravel()); tw = stage.mesh("right", v * MX, F[:, ::-1]); bpy.ops.object.select_all(action="DESELECT"); ob.select_set(True); bpy.context.view_layer.objects.active = ob; bpy.ops.object.bake(type="AO", margin=8, use_clear=True)
    a = np.empty(res * res * 4, np.float32); im.pixels.foreach_get(a); bpy.data.objects.remove(ob); bpy.data.objects.remove(tw); return a.reshape(res, res, 4)[..., 0]


def sample(A, at, res):
    k = A.shape[0] / res; y, x = np.divmod(at, res); fy, fx = (y + .5) * k - .5, (x + .5) * k - .5; y0, x0 = np.clip(fy.astype(int), 0, A.shape[0] - 2), np.clip(fx.astype(int), 0, A.shape[0] - 2); ty, tx = np.clip(fy - y0, 0, 1), np.clip(fx - x0, 0, 1)
    return (A[y0, x0] * (1 - tx) + A[y0, x0 + 1] * tx) * (1 - ty) + (A[y0 + 1, x0] * (1 - tx) + A[y0 + 1, x0 + 1] * tx) * ty


def snap(sh, P, z):
    """The nearest place on the sculpt. Around the eye, the place straight behind it, so that the lids stay whole."""
    p, n = sh.S.project(P, 3, maxstep=.02 * z); q = (sh.head_inv(P) - sh.EYE_C) / sh.eye_r; u, v = sh.eye_axes; m = (np.hypot(q @ u, q @ v) < 1.45) & (q @ sh.EYE_DIR > .1) & (np.linalg.norm(q, axis=1) < 1.9)
    d = sh.head_rot() @ sh.EYE_DIR; r = sh.eye_r * sh.HEAD_S; x = P[m] + d * r * .6
    for _ in range(60): x -= d * (sh.S.eval(x) * .7)[:, None]
    g = sh.S.grad(x, 2e-4); p[m], n[m] = x, g / np.maximum(np.linalg.norm(g, axis=1, keepdims=True), 1e-9); return p, n


def main():
    W, out, form, res = argv[0], argv[1], argv[2], int(argv[3]); os.makedirs(out, exist_ok=True); stage.reset(); d = dict(np.load(os.path.join(W, "model.npz"))); sh = shape.Sheep(form); z = sh.size; v, F, uv, part = d[form].astype(float), d["f"], d["uv"], d["part"]; A = occlusion(d, form, min(res, 1024), z); log("occlusion baked")
    vn = normals(d, form); T, sg, Nl = tangents(v, F, uv, vn); M = Map(F, uv, res); P = M.corners(v[F].reshape(-1, 3)); nl = M.corners(Nl); nl /= np.linalg.norm(nl, axis=1, keepdims=True); tl = M.corners(T); tl /= np.maximum(np.linalg.norm(tl, axis=1, keepdims=True), 1e-9); sl = np.sign(M.corners(sg)); t = M.corners(d["t"]); which = part[M.face[M.tri]]
    p, n = P.copy(), nl.copy(); b = which == 0; key = hashlib.sha1(sh.S.P.tobytes() + sh.S.A.tobytes() + d[form].tobytes() + uv.tobytes()).hexdigest()[:12]; f = os.path.join(W, f"snap_{form}_{res}_{key}.npz")       # the slow part, kept for the next try at the colours
    if not os.path.exists(f): x, y = snap(sh, P[b], z); np.savez(f, p=x, n=y)
    k = np.load(f); p[b], n[b] = k["p"], k["n"]; off = np.linalg.norm(p - P, axis=1); lost = b & ((off > .035 * z) | ((n * nl).sum(1) < .05)); p[lost], n[lost] = P[lost], nl[lost]; log("texels", len(P), "| median way to the sculpt, mm", round(1e3 * float(np.median(off[b])), 2), "| kept on the low-poly surface", f"{lost.mean():.2%}")
    h, c, ro = np.zeros(len(P)), np.zeros((len(P), 3)), np.zeros(len(P)); L = detail.locks(sh, v[:int(d["nbody"])], F[part == 0]); log("locks", len(L[0])); h[b], c[b], ro[b] = detail.body(sh, p[b], n[b], L)
    for i, name in enumerate(d["name"]):
        m = which == i
        if i: h[m], c[m], ro[m] = getattr(detail, str(name))(sh, p[m], n[m], t[m])
    lab = np.r_[d["label"], 20 + part[part > 0]][M.face[M.tri]]; nn = n - M.gradient(p, h, lab); nn /= np.linalg.norm(nn, axis=1, keepdims=True); B = np.cross(nl, tl) * sl[:, None]; q = np.stack([(nn * tl).sum(1), (nn * B).sum(1), np.maximum((nn * nl).sum(1), .10)], 1); q /= np.linalg.norm(q, axis=1, keepdims=True)
    pad = max(8, res // 128); path = lambda s: os.path.join(out, f"T_Sheep{'' if form == 'Ewe' else form}_{s}.png"); save(path("Normal"), M.finish(q * .5 + .5, pad))
    # hollows between clumps and locks are darker than the bake at the low-poly surface knows
    H = M.full((((p - P) * nl).sum(1) + h) * b); K = M.full(b.astype(float)); r = max(2, int(round(.014 * z * 1.47e3 * res / 2048)))
    def box(q, ax): c_ = np.cumsum(np.pad(q, [(r + 1, r) if k == ax else (0, 0) for k in (0, 1)], mode="edge"), ax, dtype=np.float64); m = q.shape[ax]; return (np.take(c_, np.arange(2 * r + 1, 2 * r + 1 + m), ax) - np.take(c_, np.arange(m), ax)) / (2 * r + 1)
    blur = lambda q: box(box(q, 0), 1); low = (H.reshape(-1)[M.at] - (blur(H) / np.maximum(blur(K), 1e-3)).reshape(-1)[M.at]) * b; cav = np.clip(1 + low / (.0065 * z) * .42, .42, 1); ao = np.clip(sample(A, M.at, res), 0, 1); eye = ro < .1; cav[eye] = 1
    c = c * (.50 + .50 * ao * cav)[:, None] ** .75; save(path("BaseColor"), M.finish(np.clip(c, 0, 1), pad)); save(path("ORM"), M.finish(np.stack([np.clip(ao * cav, 0, 1), np.clip(ro, .04, 1), np.zeros(len(ro))], 1), pad)); log(form, "saved")


if __name__ == "__main__": main()
