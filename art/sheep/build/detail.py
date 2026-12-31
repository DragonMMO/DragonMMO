"""Surface detail as functions of position: height (metres), colour (sRGB) and roughness. bake.py asks for it texel by texel."""
from common import *  # noqa: F403

col = lambda *c: np.array(c, np.float32)
gauss = lambda x, w: np.exp(-(x / w) ** 2)
tint = lambda c, k, t: mix(c, col(*k), np.clip(t, 0, 1)[:, None])
LOOK = {"Ewe": dict(tip=(.905, .865, .775), root=(.60, .505, .385), dirt=.55), "Ram": dict(tip=(.865, .815, .715), root=(.53, .43, .32), dirt=.8), "Lamb": dict(tip=(.940, .915, .860), root=(.72, .64, .54), dirt=.35)}


def locks(sh, v, F):
    """Seeds of the wool locks: place, normal, the way each one hangs, radius."""
    full = sh.S; out = []; p, n = scatter_on(v, F, 260000); p, n = full.project(p, 3); p[:, 0] = np.abs(p[:, 0]); ok = sh.fleece.eval(p) < sh.skin.eval(p) + .004 * sh.size; p, n = p[ok], n[ok]
    P0, N0 = p, n; near = np.linalg.norm(sh.head_inv(p), axis=1); R0 = .0225 * sh.lump / .044 * np.where(p[:, 2] < sh.FORE["elbow"][2], .85, 1.0) * mix(.72, 1, ss(.3, .9, near))
    for size, seed in ((1.15, 21), (.52, 22)):                  # large tufts, and small ones on top
        r = R0 * size; i = sprinkle(P0, N0, r, seed); p, n, r = P0[i], N0[i], r[i]; rng = np.random.default_rng(seed); g = V(0, .45, -1) + rng.normal(size=(len(p), 3)) * .45; g -= n * (g * n).sum(1, keepdims=True); g /= np.linalg.norm(g, axis=1, keepdims=True); m = p[:, 0] < .06 * sh.size
        out += [np.concatenate([a, a[m] * (MX if a.ndim > 1 else 1)]) for a in (p, n, g, r * .60, rng.uniform(1.0, 1.9, len(p)))]
    return out


def hair(p, d, freq, seed):
    """Short hair lying along d: noise drawn out in that direction."""
    return fbm(p - d * (p * d).sum(1, keepdims=True) * .90, freq, 3, .6, seed)


def body(sh, p, n, L):
    z = sh.size if sh.form == "Lamb" else 1.0; k = LOOK[sh.form]; h = sh.head_inv(p); N_ = len(p)
    # ---- wool: soft tufts in two sizes. From the tip of each one the fibres run outwards in a swirl
    def tufts(q, L, seed, count):
        i, f1, f2, u, v = cells(q, n, *L); rng = np.random.default_rng(seed); m = max(i.max() + 1, 1); swirl, phase, tone, bend = rng.choice([-1.0, 1.0], m)[i] * rng.uniform(1.2, 2.6, m)[i], rng.uniform(0, 6.28, m)[i], rng.normal(0, 1, m)[i], rng.uniform(0, .35, m)[i]
        u = u - bend; r = np.hypot(u, v); a = np.arctan2(v, u) + swirl * r + phase; k = count / 6.28; crimp = .30 * np.sin(r * 17 + tone * 3)
        a = a + crimp * .16; fibre = fbm(np.c_[np.cos(a) * k + i * 3.71, np.sin(a) * k + i * 1.37, r * 1.1 + i * .77], 1.6, 3, .62, seed); return f1, ss(0, .55, f2 - f1), r, fibre, tone
    c0 = .0225 * sh.lump / .044; wob = np.stack([fbm(p, 1.35 / c0, 3, .55, q) for q in (31, 32, 33)], 1)
    f1, gap, r, fib, tone = tufts(p + wob * c0 * .34, L[:5], 4, 15); g1, gap2, _, fib2, tone2 = tufts(p + wob * c0 * .22, L[5:], 6, 9)
    dome = np.exp(-1.15 * np.clip(f1, 0, 2) ** 2) * (.55 + .45 * gap); small = np.exp(-1.0 * np.clip(g1, 0, 2) ** 2) * (.5 + .5 * gap2); s = sh.lump / .044; far = ss(.05, .40, r)
    hw = s * (.0056 * dome + .0026 * small + .0017 * fib * far + .0011 * fib2)
    deep = np.clip(.95 - .78 * dome - .28 * small - .30 * fib * far - .16 * fib2, 0, 1) ** 1.2
    cw = mix(col(*k["tip"]), col(*k["root"]), deep[:, None]) * (1 + .022 * tone + .012 * tone2 + .05 * fbm(p, 9 / z, 3, .5, 35))[:, None]
    soil = k["dirt"] * np.clip(ss(.46 * z, .30 * z, p[:, 2]) * .75 + .55 * ss(.40 * z, .53 * z, p[:, 1]) * ss(.66 * z, .50 * z, p[:, 2]) + .22 * ss(.05, .5, fbm(p, 5 / z, 4, .55, 37)), 0, 1); cw = cw * mix(np.ones(3), col(.80, .69, .55), soil[:, None])
    # ---- bare parts: short dark hair on face and legs
    head = (h[:, 1] > -.5) & (p[:, 2] > sh.FORE["elbow"][2]); d = np.where(head[:, None], sh.head_rot() @ V(0, -1, -.25), V(0, .12, -1)); d = d - n * (d * n).sum(1, keepdims=True); d /= np.maximum(np.linalg.norm(d, axis=1, keepdims=True), 1e-6)
    st = hair(p, d, 620 / z, 41); st2 = hair(p, d, 210 / z, 43); hs = .00022 * z * st + .00025 * z * st2; cs = np.tile(col(.100, .086, .080), (N_, 1)) * (1 + .35 * st + .30 * st2)[:, None]
    cs = tint(cs, (.205, .155, .125), .45 * ss(-.1, .6, fbm(p, 14 / z, 3, .5, 45))); ro = np.full(N_, .72) + .08 * st
    if sh.form == "Lamb": cs = cs * 1.12
    muz = head * ss(.80, .93, along(sh, h[:, 1])); cs = tint(cs, (.235, .195, .180), .55 * muz); ro = mix(ro, .46, muz); hs = hs * (1 - .6 * muz) + .00016 * z * muz * fbm(p, 420 / z, 3, .6, 47)                             # bare skin of the nose
    for line, w in (([(.030, 1.000, -.098), (.056, .985, -.068), (.084, .945, -.044), (.098, .900, -.040)], .013), ([(0, .990, -.166), (.055, .968, -.170), (.100, .900, -.164), (.130, .800, -.148), (.142, .700, -.130)], .008)):      # nostrils and mouth
        C = sh.bend(np.array(line)); q = np.min([np.linalg.norm(h - (x + (y - x) * np.clip((h - x) @ (y - x) / ((y - x) @ (y - x)), 0, 1)[:, None]), axis=1) for x, y in zip(C[:-1], C[1:])], 0); cs = tint(cs, (.022, .016, .016), .95 * head * np.exp(-(q / w) ** 4))
    low = (~head) * ss(.10 * z, .02 * z, p[:, 2]); cs = tint(cs, (.30, .245, .19), .45 * low * (.6 + .6 * st2))                                                                                                                                          # dust near the ground
    # ---- eye: amber, with the level slit of a grazer
    q = (h - sh.EYE_C) / sh.eye_r; ax, ay = sh.eye_axes; e = np.linalg.norm(q, axis=1); x, y, o = q @ ax, q @ ay, q @ sh.EYE_DIR; ball = (e < 1.006) & (o > .15) & head; near = head & (o > -.2)
    lid = near * gauss(np.maximum(np.hypot(x / 1.05, y / .62) - 1, 0), .16) * ~ball; cs = tint(cs, (.040, .030, .028), .85 * lid); cs = tint(cs, (.30, .22, .175), .35 * near * gauss(np.hypot(x / 1.35, y / .95) - 1, .16) * ~ball); ro = mix(ro, .40, lid)
    g = sh.head_rot().T @ V(0, -1, 0); g = unit(g - sh.EYE_DIR * (g @ sh.EYE_DIR)); sx, sy = q @ g, q @ np.cross(sh.EYE_DIR, g); rr = np.hypot(x, y) / .70; an = np.arctan2(y, x); spoke = fbm(np.c_[np.cos(an) * 3, np.sin(an) * 3, rr * .8], 2.6, 3, .6, 49); ce = mix(col(.50, .37, .19), col(.25, .16, .075), ss(.25, .95, rr)[:, None]) * (1 + .28 * spoke)[:, None]; ce = tint(ce, (.10, .065, .045), ss(.76, 1.0, rr))
    slit = np.abs(sx / .47) ** 3.2 + np.abs(sy / .175) ** 2.6; ce = tint(ce, (.012, .010, .012), ss(1.25, .85, slit)); cs = np.where(ball[:, None], ce, cs); ro = np.where(ball, .06, ro); hs = np.where(ball | (lid > .5), 0, hs)
    # ---- where the wool ends
    t = sh.skin.eval(p) - sh.fleece.eval(p); wool = ss(-.0022, .0016, t / z + .0016 * fbm(p, 160 / z, 3, .6, 51)); wool = np.where(ball | (near & (e < 1.5)), 0, wool); wool = np.maximum(wool, head * ss(.10, -.02, h[:, 1]))      # behind the face there is wool even where the fleece is thin
    return mix(hs, hw, wool), mix(cs, cw, wool[:, None]), mix(ro, .93, wool)


def along(sh, f):
    """Place along the head as on the ewe."""
    return np.where(f > .35, .35 + (f - .35) / sh.snout, f)


def ear(sh, p, n, t):
    z = sh.size if sh.form == "Lamb" else 1.0; a, s = t[:, 0], t[:, 1]; d = np.tile(unit(V(1, .1, -.1)), (len(p), 1)); st = hair(p, d, 620 / z, 61); st2 = hair(p, d, 200 / z, 63); inside = ss(.035, .10, a) * ss(.465, .40, a) * ss(1.0, .75, s)
    c = np.tile(col(.100, .086, .080), (len(p), 1)) * (1 + .35 * st + .3 * st2)[:, None]; c = tint(c, (.43, .285, .245), .85 * inside * (1 + .25 * st2)); vein = fbm(np.c_[a * 2, s * 1.5, a * 0], 3.0, 3, .5, 65, True); c = tint(c, (.30, .17, .15), .4 * inside * ss(.55, .85, vein))
    return .00022 * z * st + .0003 * z * st2, c, np.full(len(p), .70)


def hoof(sh, p, n, t):
    z = sh.legs; s = t[:, 1]; ring = np.sin(s * 46 + 1.5 * fbm(p, 60, 2, .5, 71)); fib = fbm(p * [1, 1, .15], 900, 3, .6, 73); c = mix(col(.125, .105, .095), col(.36, .305, .245), (ss(.25, .85, s) * (.65 + .5 * fbm(p, 55, 3, .5, 75)))[:, None]) * (1 + .10 * ring + .22 * fib)[:, None]
    c = tint(c, (.10, .085, .078), ss(.16, .06, s)); return (.00030 * ring + .00020 * fib) * z, c, np.full(len(p), .48) + .1 * fib


def horn(sh, p, n, t):
    """Close growth rings, deep at the root and gone at the tip."""
    a, s = t[:, 0] * 2 * np.pi, t[:, 1]; w = 2 * np.pi * (30 * s ** .92 + .22 * np.sin(a + 1) + .12 * np.sin(2 * a + 2 + 9 * s) + .35 * fbm(np.c_[s * 6, np.cos(a), np.sin(a)], 1.2, 3, .5, 81)); ridge = np.abs(np.sin(w / 2)) ** .7; fade = ss(1.0, .55, s); fib = fbm(np.c_[np.cos(a) * 3, np.sin(a) * 3, s * 7], 5, 4, .6, 83)
    c = mix(col(.40, .310, .215), col(.70, .595, .435), (ridge * .8 + .2 * fade)[:, None]) * (1 + .20 * fib)[:, None]; c = tint(c, (.24, .185, .14), .75 * ss(.80, 1.0, s)); c = tint(c, (.30, .22, .15), .5 * ss(.10, .0, s))
    return .0030 * ridge * fade + .0004 * fib, c, .52 + .12 * (1 - ridge)
