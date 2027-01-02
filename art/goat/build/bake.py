"""Paints one form. bake.py -- workdir outdir Doe|Buck|Kid res
Texel by texel, with the sheep's tools: rasterise the UVs, snap each texel to the sculpt, ask detail.py for height, colour and
roughness there, and write the difference to the low-poly surface as a tangent-space normal map (OpenGL, green up)."""
import hashlib, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *  # noqa: F403
import stage, shape, detail, parts
B = sheep("bake"); log = B.log


def normals(d, form):
    """For the left half, as the whole goat has them. Long hair takes the normal of the skin at its roots, so that it doesn't look stuck on."""
    vn = B.normals(d, form); nb = int(d["nbody"]); lean = d["lean_" + form].astype(float); m = np.linalg.norm(lean, axis=1) > .5; k = .7 * ss(0, 1.1, d["deep"])[m, None]; vn[nb:][m] = unit3(lean[m] * (1 - k) + vn[nb:][m] * k); return vn


def main():
    W, out, form, res = argv[0], argv[1], argv[2], int(argv[3]); os.makedirs(out, exist_ok=True); stage.reset(); d = dict(np.load(os.path.join(W, "model.npz"))); sh = shape.Goat(form); z = sh.size; v, F, uv, part = d[form].astype(float), d["f"], d["uv"], d["part"]; A = B.occlusion(d, form, min(res, 1024), z); log("occlusion baked")
    vn = normals(d, form); T, sg, Nl = B.tangents(v, F, uv, vn); M = B.Map(F, uv, res); P = M.corners(v[F].reshape(-1, 3)); nl = unit3(M.corners(Nl)); tl = unit3(M.corners(T)); sl = np.sign(M.corners(sg)); t = M.corners(d["t"]); which = part[M.face[M.tri]]
    p, n = P.copy(), nl.copy(); b = which == 0; key = hashlib.sha1(sh.S.P.tobytes() + sh.S.A.tobytes() + d[form].tobytes() + uv.tobytes()).hexdigest()[:12]; f = os.path.join(W, f"snap_{form}_{res}_{key}.npz")       # the slow part, kept for the next try at the colours
    if not os.path.exists(f): x, y = B.snap(sh, P[b], z); np.savez(f, p=x, n=y)
    k = np.load(f); p[b], n[b] = k["p"], k["n"]; m = b & (p[:, 2] > sh.FORE["elbow"][2] + .02 * z) & (p[:, 1] > sh.NECK[1, 0]); n[m] = unit3(sh.S.grad(p[m], .007 * z))                      # the trunk only has soft forms
    off = np.linalg.norm(p - P, axis=1); lost = b & ((off > .030 * z) | ((n * nl).sum(1) < .05)); p[lost], n[lost] = P[lost], nl[lost]; log("texels", len(P), "| median way to the sculpt, mm", round(1e3 * float(np.median(off[b])), 2), "| kept on the low-poly surface", f"{lost.mean():.2%}")
    h, c, ro = np.zeros(len(P)), np.zeros((len(P), 3)), np.zeros(len(P)); L = detail.locks(sh, v[:int(d["nbody"])], F[part == 0]); log("tufts", len(L[0]) + len(L[5])); h[b], c[b], ro[b] = detail.body(sh, p[b], n[b], L)
    for i, name in enumerate(d["name"]):
        m = which == i; more = (str(d["key"][i]),) if name == "hair" else ()
        if i: h[m], c[m], ro[m] = getattr(detail, str(name))(sh, p[m], n[m], t[m], *more)
    lab = np.r_[d["label"], 20 + part[part > 0]][M.face[M.tri]]; nn = unit3(n - M.gradient(p, h, lab)); S = np.cross(nl, tl) * sl[:, None]; q = unit3(np.stack([(nn * tl).sum(1), (nn * S).sum(1), np.maximum((nn * nl).sum(1), .10)], 1))
    pad = max(8, res // 128); path = lambda s: os.path.join(out, f"T_{file(form)}_{s}.png"); B.save(path("Normal"), M.finish(q * .5 + .5, pad)); ao = np.clip(B.sample(A, M.at, res), 0, 1); ao[ro < .1] = 1
    B.save(path("BaseColor"), M.finish(np.clip(c, 0, 1), pad)); B.save(path("ORM"), M.finish(np.stack([ao, np.clip(ro, .04, 1), np.zeros(len(ro))], 1), pad)); log(form, "saved")


if __name__ == "__main__": main()
