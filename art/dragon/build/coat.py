"""What the game needs to colour each dragon by its own traits. blender -b -P coat.py -- workdir outdir set res [formdir Baby]
set: body head wing hard eye. The pictures of bake.py have the colours of one dragon in them. These here have none:

Detail  how light each scale, vein and ring is, compared with the plain colour there (half of it, so 128 is the same).
        Alpha on skin: 0 in the mouth, 128 on scales, 255 on the plates of the belly
Where   skin: height from belly to back, how far along the body, and the cosine and sine of that, which makes it exact
        wing: from the arm to the edge, flesh and bones, blotches, veins
        hard: from root to tip, rings, what it is (horn, spine, claw, tooth), noise
        eye: from the middle of the iris outwards, pupil, light around the pupil
Fields  skin: two noises for spots, one for large blotches, and how close to paws, nose and the end of the tail
        wing: two noises for spots, distance from the wrist, distance from the middle of the eye on it
Cells   skin: distance from the lines of a net, a number of chance for each scale, lips and cheeks (255) or throat (0),
        and the mask around the eyes

Scales have a single value each, that of their middle, as real ones have one colour. For a hatchling only Detail differs."""
import os, struct, sys, zlib
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np
import bake, detail, forms, parts, regions, shape, stage, wings
from bake import Map, low_normals, log
from detail import Body, cells, fbm, gauss, mix, polyline, ss, wing_layout
from shape import V, jaw_open

GREY = .30
MOUTH = np.array([.60, .30, .27], np.float32)
argv = sys.argv[sys.argv.index("--") + 1:]


def save(path, img):
    """All four channels as they are. Row 0 of img is the bottom."""
    h, w = img.shape[:2]; px = np.clip(img[::-1] * 255 + .5, 0, 255).astype(np.uint8)
    raw = np.c_[np.zeros((h, 1), np.uint8), px.reshape(h, -1)].tobytes()
    chunk = lambda kind, d: struct.pack(">I", len(d)) + kind + d + struct.pack(">I", zlib.crc32(kind + d))
    open(path, "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 4)) + chunk(b"IEND", b""))


def score(x, ref=None):
    """A noise as a picture: 128 is its middle, and 255 is three times its usual swing."""
    r = x if ref is None else ref; return np.clip((x - r.mean()) / max(r.std(), 1e-6) / 6 + .5, 0, 1)


ends = lambda B: B.part >= 4


def layout(S, p, n):
    """All fields of the skin at some points."""
    B = Body(S, p, n); w = B.w; trunk = B.part == 0
    n1, n2, n3 = fbm(p, 1.7, 4, .5, 41), fbm(p, 5.5, 4, .55, 43), fbm(p, 14, 3, .5, 47)
    out = np.clip(n[:, 0], -1, 1); hz = B.h[:, 2]; jz = jaw_open(B.h, -shape.JAW_OPEN)[:, 2]
    # height: 0 under the belly, 1 along the spine. Legs are dark outside and pale inside
    fore = .30 + .34 * ss(-.5, .85, out) * ss(1.9, .5, B.limb); hind = fore
    arm = .34 + .36 * ss(-.3, .8, n[:, 2]); head = np.interp(hz, [-.2, -.05, .02, .10, .21, .26], [.08, .25, .38, .52, .82, .95]); jaw = np.interp(jz, [-.16, -.10, -.04, .02], [.08, .20, .36, .45])
    H = sum(w[:, k] * q for k, q in enumerate(((B.ang + 90) / 180, fore, hind, arm, head, jaw)))
    # along the body, in units of a bar. It goes on from the trunk into the legs
    st = B.s / .52 + .55 * np.cos(np.radians(B.ang)) ** 2

    s6, s13 = AT(7.0), AT(12.0); hy = B.h[:, 1]
    along = sum(w[:, k] * q for k, q in enumerate((st, s6 + B.limb / .30, s13 + B.limb / .30, s6 + B.limb / .34, -hy * 1.6, -hy * 1.6))) + 3.0
    far = np.where(trunk, ss(15.0, 19.6, B.i), np.where(ends(B), .85 * ss(.42, .98, hy), np.where(B.part == 3, .7 * ss(1.2, 3.2, B.limb), ss(.75, 1.75, B.limb))))
    z1, z2 = fbm(p, 4.4, 2, .35, 67) + .10 * n3, fbm(p, 4.9, 2, .35, 167) + .10 * n3
    # a net of cells, smaller on head and paws
    size = np.where(ends(B), .13, np.where(trunk, .27, np.interp(B.limb, [0, 1.6], [.24, .12]))); size = np.where(trunk, np.interp(B.i, [0, 3, 13, 19], [.16, .25, .27, .13]), size)
    q = p / size[:, None] + .22 * np.c_[n2, n3, n1]; edge = net(q)
    chance = np.abs(np.modf(np.sin((p * [127.1, 311.7, 74.7]).sum(1)) * 43758.5453)[0])
    f = hy; z = np.interp(f, shape.lip_curve()[:, 1], shape.lip_curve()[:, 2])
    lips = np.where(B.part == 4, gauss(hz - z - .012, .042), 0) * ss(.12, .30, f) * np.clip(.78 + .5 * n2, 0, 1)
    cheek = .8 * gauss(np.linalg.norm((B.h - V(.17, .17, .02)) * [1, .8, 1.2], axis=1), .085) * ss(-.2, .5, n3 + .2) * ends(B)
    throat = np.where(trunk, ss(-12, -48, B.ang) * ss(6.2, 3.6, B.i), 0); throat = np.maximum(throat, np.where(B.part == 5, ss(-.06, -.12, jz), 0))
    accent = .5 + .5 * np.clip(np.maximum(lips, cheek), 0, 1) - .5 * throat
    streak = gauss(hz - np.interp(f, [0, .2, .39, .6, .85], [.02, .075, .118, .100, .078]), .020 + .02 * np.abs(n2)) * (B.part == 4) * ss(.95, .75, f)
    ring = gauss(np.maximum(B.eye - 1.05, 0), .55) * ends(B)
    bars = ss(.25, .7, np.sin(f * 62 + 1.5 * n2) + .3 * n3) * np.where(ends(B), gauss(np.where(B.part == 4, hz - z - .02, jz + .085), .055), 0) * ss(.15, .35, f)
    mask = np.clip(np.maximum(np.maximum(streak, ring), .7 * bars), 0, 1)
    a = np.pi * along
    return np.stack([np.clip(H, 0, 1), along / 28, np.cos(a) * .5 + .5, np.sin(a) * .5 + .5, z1, z2, n1, far, edge, chance, accent, mask], 1)




def net(q):
    """Distance from the walls between cells: 0 there, about 1 in the middle of one."""
    base = np.floor(q); best = np.full((2, len(q)), 9.0)
    for d in np.ndindex(3, 3, 3):
        c = base + np.array(d) - 1; j = np.abs(np.modf(np.sin(c @ np.array([[127.1, 269.5, 113.5], [311.7, 183.3, 271.9], [74.7, 246.1, 124.6]])) * 43758.5453)[0])
        e = np.linalg.norm(c + .15 + .7 * j - q, axis=1); less = e < best[0]; best[1] = np.where(less, best[0], np.minimum(best[1], e)); best[0] = np.minimum(best[0], e)
    return np.clip((best[1] - best[0]) / .55, 0, 1)


def scaled_ao(O, name, M, res):
    """The occlusion of ao.py at each texel."""
    f = os.path.join(O, f"ao_{name}.npy")
    if not os.path.exists(f): return np.ones(len(M.at))
    A = np.load(f); k = A.shape[0] / res; y, x = np.divmod(M.at, res); fy, fx = (y + .5) * k - .5, (x + .5) * k - .5
    y0, x0 = np.clip(fy.astype(int), 0, A.shape[0] - 2), np.clip(fx.astype(int), 0, A.shape[0] - 2); ty, tx = np.clip(fy - y0, 0, 1), np.clip(fx - x0, 0, 1)
    return np.clip((A[y0, x0] * (1 - tx) + A[y0, x0 + 1] * tx) * (1 - ty) + (A[y0 + 1, x0] * (1 - tx) + A[y0 + 1, x0 + 1] * tx) * ty, 0, 1)


def eye(res, young):
    y, x = np.mgrid[0:res, 0:res]; x = (x + .5) / res * 2 - 1; y = (y + .5) / res * 2 - 1
    r = np.hypot(x, y); a = np.arctan2(y, x); q = np.c_[np.cos(a).ravel() * 3, np.sin(a).ravel() * 3, r.ravel() * 5].astype(np.float32)
    F = lambda k, z, s, o=4, g=.6: fbm(q * [k, k, z], 2.2, o, g, s, True).reshape(res, res)
    f1, f2, f3 = F(3.0, .8, 161), F(7.0, 1.2, 163), F(1.0, 3.0, 165); I = .345 if young else .285; t = r / I
    if young:                                                    # threads that run outwards, and a dark net between them
        g1, g2, g4, g5 = ((f - .63) / .16 for f in (f1, f2, F(13.0, 1.6, 167, 3, .55), F(4.0, 5.0, 169, 3, .55)))
        fibre = np.clip(1 + .13 * g1 + .17 * g2 + .17 * g4, .45, 1.6) * (1 - .55 * ss(.1, 1.5, .7 * g5 + .5 * g2 + .3 * g1) * ss(.30, .60, t)); fibre = mix(fibre, .16, ss(.78, 1.0, t + .025 * g1 + .015 * g2))
    else: fibre = (.74 + .30 * f1 + .16 * f2) * (1 - .80 * ss(.80, 1.0, t))
    white = ss(.97, 1.03, t); fibre = mix(fibre, (.42 - .10 * ss(.35, .9, r)) * (1 + .3 * f3), white)
    w = .036; sl = np.sqrt((x / (w * (1 + .1 * f3))) ** 2 + (y / .215) ** 2)
    one = np.ones_like(t)
    return np.stack([fibre * .5] * 3 + [one], 2), np.stack([np.clip(t / 1.25, 0, 1), ss(1.12, .92, sl), ss(3.4, 1.0, sl), one], 2)


AT = None


def main():
    global AT
    W, OUT, name, res = argv[0], argv[1], argv[2], int(argv[3]); form = argv[5] if len(argv) > 5 else ""; O = argv[4] if form else W; young = form == "Baby"
    stage.reset(); os.makedirs(OUT, exist_ok=True)
    path = lambda s: os.path.join(OUT, f"T_Dragon{form}_{name.capitalize()}_{s}.png"); pad = max(8, res // 128)
    if name == "eye":
        d, w = eye(res, young); save(path("Detail"), d); young or save(path("Where"), w); return
    d = np.load(os.path.join(W, "model.npz")); v = d["v"]
    if name in ("body", "head"):
        S = shape.build(); lb = np.load(os.path.join(W, "low_body.npz")); vn = low_normals(lb["v"], lb["f"])[:len(v)]; F, uv = d[name + "_f"], d[name + "_uv"]; nt = len(F)
        if name == "head": vt, ft, ut = d["tongue_v"], d["tongue_f"], d["tongue_uv"]; vn = np.vstack([vn, low_normals(vt, ft)]); F = np.vstack([F, ft + len(v)]); uv = np.vstack([uv, ut]); v = np.vstack([v, vt])
        M = Map(F, uv, res); P = M.corners(v[F].reshape(-1, 3)); nl = M.corners(vn[F].reshape(-1, 3)); nl /= np.linalg.norm(nl, axis=1, keepdims=True); skin = M.face[M.tri] < nt
        p, n = P.copy(), nl.copy(); p[skin], n[skin] = S.project(P[skin], 2, maxstep=.03)
        off = np.linalg.norm(p - P, axis=1); lost = skin & ((off > .06) | ((n * nl).sum(1) < .15)); p[lost], n[lost] = P[lost], nl[lost]
        sd = dict(np.load(os.path.join(W, "seeds.npz"))); grey = np.full(3, GREY, np.float32); detail.PALETTE[form] = (grey,) * 6 + (grey * .34,)
        c = np.empty((len(P), 3)); c[skin] = detail.body(S, p[skin], n[skin], sd, form)[1]; B = Body(S, p[skin], n[skin]); mouth = np.ones(len(P)); mouth[skin] = B.mouth; plates = np.zeros(len(P)); plates[skin] = ss(.45, .55, B.belly) * (1 - B.mouth)
        if (~skin).any(): q = np.vstack([np.zeros((nt * 4, 2)), d["tongue_t"]]); c[~skin] = detail.tongue(P[~skin], M.corners(q)[~skin], form)[1]
        plain = mix(grey, MOUTH * (1.35 if young else 1), mouth[:, None]); ratio = c / plain * ((.45 + .55 * scaled_ao(O, name, M, res)) ** .8)[:, None]
        save(path("Detail"), M.finish(np.c_[np.clip(ratio * .5, 0, 1), .5 - .5 * mouth + .5 * plates], pad)); log(name, form, "detail")
        if young: return
        T = Body(S, sd["p"], sd["n"]); t = T.part == 0; o = np.argsort(T.i[t]); ti, ts = T.i[t][o], (T.s / .52 + .55 * np.cos(np.radians(T.ang)) ** 2)[t][o]
        AT = lambda i: float(np.median(ts[np.abs(ti - i) < .15]))
        own = layout(S, sd["p"], sd["n"]); ids = np.maximum(cells(p[skin], n[skin], sd["p"], sd["n"], sd["t"], sd["r"], sd["a"])[:, 0].astype(int), 0)
        f = own[ids]; free = plates[skin] + B.mouth > .4; f[free] = layout(S, p[skin][free], n[skin][free])
        for k in (4, 5, 6): f[:, k] = score(f[:, k], own[:, k])
        a = np.zeros((len(P), 12)); a[skin] = f; a[~skin] = [.5, .1, .5, .5, .5, .5, .5, 0, 1, .5, .5, 0]
        for k, s in enumerate(("Where", "Fields", "Cells")): save(path(s), M.finish(a[:, k * 4:k * 4 + 4], pad))
        log(name, "fields; along", np.round([own[:, 1].min(), own[:, 1].max()], 3), "scales", len(own))
    elif name == "wing":
        v, F, uv = d["wing_v"], d["wing_f"], d["wing_uv"]; w = wings.build(); M = Map(F, uv, res); p = M.corners(v[F].reshape(-1, 3)); edge = M.corners(w["info"]["v"][F].ravel()); top = (d["wing_side"][M.face[M.tri]] == 0).astype(float)
        # the same surface as in detail.wing
        who, dist, at, _, arm, fl = wing_layout(p); fr = np.stack([wings.finger_r(i, at) for i in range(4)], 1)[np.arange(len(p)), who]; bone = ss(1.7, .9, dist / fr); dw = np.linalg.norm(p - shape.WING["wrist"], axis=1)
        flesh = np.clip(np.maximum(ss(.26, .05, arm[:, 1]), ss(.24, .04, fl[:, 1])), 0, 1); n1, n2, n3 = fbm(p, 1.2, 4, .5, 71), fbm(p, 6, 4, .55, 73), fbm(p, 60, 4, .55, 77); mem = (1 - bone) * (1 - .8 * flesh)
        ln = np.array([3.9, 4.3, 4.6, 4.8])[who]; wv = .16 * fbm(p, 1.6, 3, .5, 81) + .035 * fbm(p, 8, 3, .5, 82)
        def vein(slope, gap, w0, sd, far): q = (at * ln - slope * dist) / gap + wv / gap + sd * who; return ss(1.0, .25, np.abs(q - np.floor(q) - .5) * gap / (w0 * mix(1, .35, np.clip(dist / far, 0, 1)) + 5e-4)) * ss(far, far * .45, dist)
        veins = np.clip(.95 * np.maximum(vein(.85, .46, .0105, .37, .95), .8 * vein(-.55, .74, .0070, .61, .60)) + .55 * np.maximum(vein(1.5, .17, .0042, .23, .55), vein(.35, .21, .0040, .81, .42)) + .28 * ss(.055, .0, np.abs(fbm(p + .03 * np.c_[n2, n1, n2], 13, 2, .5, 95))), 0, 1) * mem
        fan = np.arctan2(p[:, 1] - shape.WING["wrist"][1], p[:, 0] - shape.WING["wrist"][0]); wr = fbm(np.c_[fan * 9, dw * .55, np.zeros(len(p))], 2.6, 4, .55, 97, True); g = np.maximum(fbm(p, 95, 1, .5, 111, True), fbm(p + 3.3, 80, 1, .5, 112, True))
        hard = np.clip(np.maximum(bone * .92, flesh * .95), 0, 1); ratio = (1 + .10 * n3 + .08 * n2 + .10 * wr * mem) * (1 + (1 - top) * .24 * (1 - hard)) * mix(1, 1 + .25 * (ss(-.1, .7, g) - .5) + .10 * n2, hard) * (1 - .55 * ss(.965, 1.0, edge) * mem)
        ratio = ratio * (.45 + .55 * scaled_ao(O, name, M, res)) ** .8; save(path("Detail"), M.finish(np.c_[np.repeat(ratio[:, None] * .5, 3, 1), top], pad))
        if young: return
        warm = np.clip(ss(.10, 1.0, edge) * .92 + .16 * n1 - .20 * gauss(dist, .15) * ss(1, .8, edge), 0, 1); spot = score(fbm(p, 2.9, 4, .55, 121))
        eye_at = np.mean([wings.finger(i, np.array([.52]))[0] for i in (1, 2)], 0); ring = np.linalg.norm((p - eye_at) * [1, 1, 1], axis=1) * (1 + .10 * n2) / 1.15
        save(path("Where"), M.finish(np.stack([warm, hard, spot, veins], 1), pad))
        save(path("Fields"), M.finish(np.stack([score(fbm(p, 2.6, 2, .35, 131) + .06 * n3), score(fbm(p, 2.9, 2, .35, 231) + .06 * n3), np.clip((dw + .16 * n1) / 8, 0, 1), np.clip(ring, 0, 1)], 1), pad)); log("wing fields")
    else:
        v, F, uv = d["hard_v"], d["hard_f"], d["hard_uv"]; M = Map(F, uv, res); p = M.corners(v[F].reshape(-1, 3)); T = M.corners(d["hard_t"]); ids, names, mats = d["hard_id"][M.face[M.tri]], list(d["hard_name"]), list(d["hard_mat"])
        th, t = T[:, 0] * 2 * np.pi, T[:, 1]; kind = np.array([{"horn": 0, "spine": 1, "claw": 2, "tooth": 3}[m] for m in mats])[ids]; rings = np.array([19 if k.startswith("horn_main") else 11 if k.startswith("horn_side") else 7 if k.startswith("horn") else 4 for k in names])[ids]
        sd = ids * 1.37; cyc = np.stack([np.cos(th), np.sin(th)], 1); n1 = fbm(np.c_[cyc * .7, t * 3 + sd], 1.6, 4, .5, 131); n2 = fbm(np.c_[cyc * 2.2, t * 2.2 + sd], 2.4, 4, .55, 133); n3 = fbm(p, 70, 4, .55, 137); fib = fbm(np.c_[cyc * 5, t * 1.1 + sd], 2.0, 3, .6, 139)
        q = t * rings + .16 * np.sin(th + sd) + .10 * np.sin(2 * th + 2 * sd) + .28 * n1; fr = q - np.floor(q); ridge = ss(0, .62, fr) * ss(1.0, .86, fr)
        ratio = (1 + (.12 if young else .22) * fib + .12 * n3) * (.45 + .55 * scaled_ao(O, name, M, res)) ** .8; save(path("Detail"), M.finish(np.c_[np.repeat(ratio[:, None] * .5, 3, 1), np.ones(len(p))], pad))
        if young: return
        save(path("Where"), M.finish(np.stack([t, np.clip(1 - ridge * (.75 + .6 * n2), 0, 1), kind / 3, np.clip(n1 * .8 + .5, 0, 1)], 1), pad)); log("hard fields")


if __name__ == "__main__":
    main()
