"""Ears, hooves and horns: closed tubes of rings, with UVs around and along. And the long hair: sheets that end in pointed locks.
Left half only; the right one is its mirror."""
from common import *  # noqa: F403
grid = sheep("parts").grid


def ear(sh, rings=10, seg=12):
    """A narrow leaf, rolled at the root and open towards the front, held out to the side."""
    kid = sh.form == "Kid"; L = .62 if kid else .56; o = sh.bend(V(.118, .015, .085)); d = unit(V(.95, -.24, .12)); nr = unit(V(.28, .80, .40)); nr = unit(nr - d * (nr @ d)); w = np.cross(d, nr)
    s = np.linspace(0, 1, rings); W = np.interp(s, [0, .12, .35, .6, .82, .95, 1], [.044, .060, .092, .088, .054, .022, .004]) * (1.10 if kid else 1); T = np.interp(s, [0, .2, .6, 1], [.036, .016, .012, .003]); C = np.interp(s, [0, .3, .7, 1], [.95, .88, .55, .1])
    droop = -.07 * s ** 2; th = np.arange(seg) * 2 * np.pi / seg; R = []
    for i in range(rings): x = np.cos(th); y = np.sin(th) * T[i] * np.sqrt(np.maximum(1 - .75 * x ** 2, .1)) + C[i] * W[i] * (x ** 2 - .45); R.append(sh.head_pt(o + d * L * s[i] + V(0, 0, droop[i]) + w * (x * W[i])[:, None] + nr * y[:, None]))
    return grid(np.array(R), "ear")


def claw(sh, leg, side, seg=12):
    """One of the two toes of a hoof: narrow, flat below, steep and pointed in front."""
    k = sh.legs; o = leg["hoof"] * V(1, 1, 0); R = []; th = np.arange(seg) * 2 * np.pi / seg
    for z, y, w, l in ((.049, .010, .0072, .0112), (.042, .008, .0095, .0156), (.030, .002, .0105, .0198), (.012, -.005, .0112, .0242), (.002, -.008, .0114, .0256), (.0, -.008, .0101, .0238), (.0005, -.008, .004, .010)):
        a, b = np.cos(th), -np.sin(th); front = np.clip(-b, 0, 1); x = a * w * (1 - .48 * front ** 2) - side * .0030 * front * (z < .04)
        x = np.where(a * side < 0, x * .84, x); R.append(o + k * np.stack([x + side * (.0116 + .05 * (.054 - z) * .5), b * l + y, np.full(seg, z) + .010 * (z > .04) * b * -.6], 1))
    return grid(np.array(R), "hoof")


def dew(sh, leg, side, rings=4, seg=6):
    """One of the two small claws behind the fetlock."""
    k = sh.legs; a = leg["fetlock"] + V(.0070 * side, .0120, -.0005) * k; d = unit(V(.14 * side, .62, -.78)); u = V(1, 0, 0) - d * d[0]; u = unit(u); w = np.cross(d, u); th = np.arange(seg) * 2 * np.pi / seg
    return grid(np.array([a + d * s * .0205 * k + k * r * (np.cos(th)[:, None] * u * 1.15 + np.sin(th)[:, None] * w * .85) for s, r in ((0, .0062), (.45, .0060), (.85, .0042), (1, .0008))]), "hoof")


# length and girth at the root in head lengths, where it points at the root and how far it bends back, in degrees from the horizon, and how far its middle and its tip lean outwards
HORN = dict(Doe=(.95, .046, 74, 62, .22, .10), Buck=(2.45, .096, 84, 128, .26, .42), Kid=(.10, .034, 66, 10, .2, .0))


def horn(sh, rings=36, seg=10):
    """Long and ridged on the buck, short and slender on the doe, and only a bud on the kid. All three have the same rings, so one grows into the other."""
    L, r0, e0, bend, out, lean = HORN[sh.form]; n = 200; s = np.linspace(0, 1, n); e = np.radians(e0 - bend * (.85 * s + .15 * s * s)) - sh.PITCH; x = np.interp(s, [0, .25, .6, 1], [.10, out, lean, -.10 if sh.form == "Buck" else .05])
    d = unit3(np.c_[x, -np.cos(e), np.sin(e)]); P = np.vstack([[0, 0, 0], np.cumsum((d[1:] + d[:-1]) / 2, 0)]) * L / (n - 1) + sh.bend(V(.060, .165, .135)); P = np.vstack([P[:1] - d[:1] * .05, P]); s = np.r_[0, s]; d = np.vstack([d[:1], d])
    w = np.interp(s, [0, .15, .4, .7, .9, .98, 1], [1, .98, .86, .58, .30, .12, .02]) * r0; t = np.linspace(0, 1, rings) * (n); i = np.minimum(t.astype(int), n - 1); f = (t - i)[:, None]; at = lambda q: q[i] * (1 - f) + q[i + 1] * f
    C, D, w = at(P), unit3(at(d)), at(w[:, None]); a = unit3(V(1, 0, 0) - D * D[:, :1]); b = np.cross(a, D); b *= np.sign(b[0] @ V(0, 1, .6)); th = np.arange(seg) * 2 * np.pi / seg; c, q = np.cos(th), np.sin(th); keel = np.clip(q, 0, 1) ** 2
    knob = np.where(np.arange(rings) % 2, 1, -1) * (.060 if sh.form == "Buck" else .018) * ss(1, .72, t / n) * ss(0, .06, t / n)
    g = grid(sh.head_pt(C[:, None] + w[:, None] * ((c * (.84 - .20 * keel))[None, :, None] * (1 + .35 * knob)[:, None, None] * a[:, None] + (q * (1 + .20 * keel))[None, :, None] * (1 + knob[:, None] * keel[None])[..., None] * b[:, None])), "horn"); g["t"][:, 1] = (g["f"].ravel() // seg) / (rings - 1); return g                                # flat on the sides, with an edge in front


# ---- long hair ------------------------------------------------------------------------------------------------------------
# length of the locks: under the neck, along the back, behind the thighs, at the tail and at the chin. A kid only has them at the tail, and the others wait under its skin
HAIRS = dict(Doe=dict(throat=.060, crest=.040, breech=.050, tail=.044, beard=.070), Buck=dict(throat=.135, crest=.066, breech=.078, tail=.062, beard=.175), Kid=dict(throat=.01, crest=.01, breech=.01, tail=.022, beard=.01))


def sheet(A, T, name, rows, out, sag, B=None, bulge=None):
    """Hair from the roots A to the tips T, and back on the other side to the roots B. `out` is how far it bulges, and `bulge` says where the side of A faces."""
    s = np.linspace(0, 1, rows); f = lambda P, o: P[:, None] * (1 - s)[None, :, None] + T[:, None] * s[None, :, None] + o[:, None] * (np.sin(np.pi * np.minimum(s * 1.15, 1)) * .5)[None, :, None] + V(0, 0, -1) * (sag[:, None] * (s ** 2 - s))[..., None] * -1
    R = f(A, out); k = s.copy(); root = np.repeat(A[:, None], rows, 1)
    if B is not None: R = np.concatenate([R, f(B, out * MX if bulge is None else -out)[:, -2::-1]], 1); k = np.r_[s, s[-2::-1]]; root = np.concatenate([root, np.repeat(B[:, None], rows - 1, 1)], 1)
    n, m = R.shape[:2]; i, j = (q.ravel() for q in np.meshgrid(np.arange(n - 1), np.arange(m - 1), indexing="ij")); q = ((0, 0), (1, 0), (1, 1), (0, 1)); ln = np.r_[0, np.cumsum(np.linalg.norm(np.diff(R[:, 0], axis=0), axis=1))]; de = np.r_[0, np.cumsum(np.linalg.norm(np.diff(R, axis=1), axis=2).max(0))]
    F = np.stack([(i + a) * m + j + b for a, b in q], 1); uv = np.stack([np.stack([ln[i + a], de[j + b]], 1) for a, b in q], 1); t = np.stack([np.stack([(i + a) / 2, k[j + b]], 1) for a, b in q], 1)      # t: which lock, and how far along it
    v = R.reshape(-1, 3); x = v[F]; flip = (np.cross(x[:, 1] - x[:, 0], x[:, 3] - x[:, 0])[j < rows - 1] @ (V(1, 0, 0) if bulge is None else bulge)).sum() < 0
    if flip: F, uv, t = F[:, ::-1], uv[:, ::-1], t[:, ::-1]
    return dict(v=v, f=F, uv=uv.reshape(-1, 2), t=t.reshape(-1, 2), name=name, root=root.reshape(-1, 3), deep=np.tile(k, n))


def comb(n, seed, size, first=0):
    """Where the tips and the gaps between them are along an edge, and how long the hair is at each. first: 1 begins with a tip."""
    rng = np.random.default_rng(seed); u = (np.arange(2 * n + 1) + np.r_[0, rng.uniform(-.30, .30, 2 * n - 1), 0]) / (2 * n); k = np.where((np.arange(2 * n + 1) + first) % 2, rng.uniform(.86, 1.20, 2 * n + 1), rng.uniform(.60, .84, 2 * n + 1)); return u, k * size(u)


def hair(sh):
    """The sheets of long hair. Sheets on the middle line have one side here and the other one in the right half."""
    z, L, kid = sh.size, HAIRS[sh.form], sh.form == "Kid"; Q, T, TL = sh.NECK, sh.TRUNK, sh.TAIL; at = lambda A, i: np.stack([np.interp(i, np.arange(len(A)), A[:, k]) for k in range(A.shape[1])], 1); nul = lambda a: a * 0
    ax = unit(np.array([0, *(Q[4, :2] - Q[0, :2])])); up = np.cross(V(1, 0, 0), ax); up = up if up[2] > 0 else -up; sink = (.014 if kid else .003) * z
    def skin(g): p, n = sh.S.project(g, 10, maxstep=.02 * z); return p.astype(float), n.astype(float)
    def lay(g, x): q = g.copy(); q[:, 0] = x; p, n = skin(q); return p - n * sink
    def fall(p, n, lift, lean=0): d = sh.flow(p) + V(lean, 0, 0); d = unit3(d - n * (d * n).sum(1, keepdims=True)); return d * np.cos(lift) + n * np.sin(lift)
    out = {}
    # under the neck, from the throat to between the legs
    shut = lambda u, a=.08: np.sqrt(np.clip(np.minimum(u, 1 - u) / a, 0, 1))                       # both halves meet at the ends
    def way(P, side=0): P, _ = skin(P * V(side, 1, 1)); P = spline(P, 8); P[:, 0] *= side; l = np.r_[0, np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))]; return lambda u: np.stack([np.interp(u * l[-1], l, P[:, k]) for k in range(3)], 1)
    i = np.linspace(3.15, .7, 7); q = at(Q, i); y = np.linspace(T[0, 0] + .02 * z, T[2, 0], 4); under = way(np.vstack([np.c_[nul(i), q[:, :2]] - up * (q[:, 4] * 1.05)[:, None], np.c_[nul(y), y, np.interp(y, T[:, 0], T[:, 1] - T[:, 4]) - .01 * z]]))
    full = lambda u: np.interp(u, [0, .12, .45, .72, .88, 1], [.05, .30, .82, 1.0, .70, .15]); u, l = comb(24, 3, full); g = under(u); m, n = skin(g); m[:, 0] = 0; n[:, 0] = 0; d = fall(m, unit3(n), .45); d[:, 0] = 0
    out["throat"] = sheet(lay(g, .042 * z * shut(u)), m + unit3(d) * (l * L["throat"])[:, None], "hair", 4, V(.024 * z, 0, 0) * shut(u)[:, None], .10 * l * L["throat"])

    # along the back of the neck and the spine
    i, j = np.linspace(4.3, .9, 7), np.linspace(1.7, 6.2, 9); q, r = at(Q, i), at(T, j); over = way(np.vstack([np.c_[nul(i), q[:, :2]] + up * (q[:, 3] * 1.05)[:, None], np.c_[nul(j), r[:, 0], r[:, 1] + r[:, 3] + .01 * z]]))
    full = lambda u: np.interp(u, [0, .06, .35, .50, .70, 1], [.30, .75, 1.0, .95, .55, .20]); u, l = comb(30, 9, full); g = over(u); m, n = skin(g); m[:, 0] = 0; n[:, 0] = 0; d = fall(m, unit3(n), .24); d[:, 0] = 0
    out["crest"] = sheet(lay(g, .016 * z * shut(u, .05)), m + unit3(d) * (l * L["crest"])[:, None], "hair", 3, V(.006 * z, 0, .002 * z) * shut(u, .05)[:, None], .0 * l)
    # behind the thighs
    t, c, p = (sh.HIND[q] for q in ("stifle", "hock", "hip")); pin = p + V(-.022, .108, .010) * z; u, l = comb(11, 13, lambda u: np.interp(u, [0, .25, .6, 1], [.12, .75, 1.0, .35])); m, n = skin(way(np.stack([pin + V(.010, .040, -.050) * z, mix(pin, t + (c - t) * .5, .45) + V(.004, .060, .030) * z, t + (c - t) * .40 + V(.002, .060, .060) * z]), 1)(u)); d = fall(m, n, .26)
    out["breech"] = sheet(lay(m, m[:, 0] + .022 * z * shut(u)), m + d * (l * L["breech"])[:, None], "hair", 3, V(.006 * z, 0, 0) * shut(u)[:, None], .0 * l, lay(m, m[:, 0] - .018 * z * shut(u)))
    # around the tail, and at the chin
    u, l = comb(7, 17, lambda u: np.interp(u, [0, .15, .45, .8, 1], [.30, .80, 1.0, .72, 0])); ax = unit(TL[-1] - TL[1]); P = np.vstack([at(TL, np.linspace(1.2, 3, 8)), TL[-1] + ax * np.linspace(.2, 1, 5)[:, None] * L["tail"]]); q = np.r_[0, np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))]; P = np.stack([np.interp(u * q[-1], q, P[:, k]) for k in range(3)], 1)
    b = unit(np.cross(V(1, 0, 0), ax)); b = b if b[1] < 0 else -b; h = b * (np.interp(u, [0, .5, .8, 1], [.024, .022, .014, 0]) * z)[:, None]; w = V(1, 0, 0) * (.62 * l * L["tail"])[:, None]; w[:, 0] = np.maximum(w[:, 0], 0); out["tail"] = sheet(P + h, P + w + ax * (.45 * l * L["tail"])[:, None], "hair", 3, b * .010 * z * (1 - u ** 4)[:, None], .0 * l, P - h, bulge=b)      # a leaf: its edge is at the side, and it is thick in the middle
    u, l = comb(6, 20, lambda u: np.interp(u, [0, .25, .5, 1], [.90, 1.0, .82, .25]), 1); H = sh.head_pt(sh.bend(np.c_[nul(u), .885 - u * .30, nul(u) - .235])); m, n = skin(H); m[:, 0] = 0; d = unit3(np.c_[nul(u), .16 - .10 * u, nul(u) - 1]); x = .052 * sh.HEAD_S / .25; out["beard"] = sheet(lay(H, x * shut(u, .22)), m + d * (l * L["beard"])[:, None], "hair", 4, V(.014 * z, 0, 0) * shut(u, .22)[:, None], .12 * l * L["beard"])

    return out


def build(sh):
    """name -> part. The order never changes."""
    return {"ear": ear(sh), "claw_f_in": claw(sh, sh.FORE, -1), "claw_f_out": claw(sh, sh.FORE, 1), "claw_h_in": claw(sh, sh.HIND, -1), "claw_h_out": claw(sh, sh.HIND, 1), "dew_f_in": dew(sh, sh.FORE, -1), "dew_f_out": dew(sh, sh.FORE, 1), "dew_h_in": dew(sh, sh.HIND, -1), "dew_h_out": dew(sh, sh.HIND, 1), "horn": horn(sh), **hair(sh)}
