"""Surface detail as functions of position: height (metres), colour (sRGB) and roughness. bake.py asks for it texel by texel."""
from common import *  # noqa: F403
import shape

col = lambda *c: np.array(c, np.float32)
gauss = lambda x, w: np.exp(-(x / w) ** 2)
tint = lambda c, k, t: mix(c, col(*k), np.clip(t, 0, 1)[:, None])
# the coat: tips and roots of the hair, the pale parts, the dark marks, how strong those are, and how rough the coat is. Then the eye, in the middle and at its edge
LOOK = {"Doe": dict(tip=(.545, .480, .382), root=(.332, .281, .217), pale=(.790, .735, .645), dark=(.205, .162, .134), marks=.85, rough=1.0, throat=.35, iris=((.600, .465, .265), (.370, .255, .125))),
        "Buck": dict(tip=(.468, .402, .312), root=(.258, .213, .164), pale=(.735, .670, .575), dark=(.140, .110, .093), marks=1.0, rough=1.35, throat=.85, iris=((.615, .465, .250), (.375, .250, .115))),
        "Kid": dict(tip=(.648, .580, .480), root=(.468, .402, .322), pale=(.850, .805, .730), dark=(.330, .267, .218), marks=.70, rough=.65, throat=.10, iris=((.400, .295, .175), (.215, .150, .090)))}


def locks(sh, v, F):
    """Seeds of the tufts that the coat falls into: place, normal, the way each one lies, radius, stretch. Large ones, and small ones on top."""
    z = sh.size; out = []; p, n = scatter_on(v, F, 420000); p, n = sh.S.project(p, 3); p, n = p.astype(float), n.astype(float); p[:, 0] = np.abs(p[:, 0]); h = sh.head_inv(p); face = ss(.02, .30, h[:, 1]) * ss(-.60, -.40, h[:, 2]); leg = ss(sh.FORE["elbow"][2], sh.FORE["knee"][2], p[:, 2]); k = mix(1, .42, np.maximum(face, leg)) * mix(1, .80, face)
    neck = ss(sh.TRUNK[1, 0], sh.NECK[1, 0], p[:, 1]) * (1 - face); k = k * (1 + neck * dict(Doe=.15, Buck=.45, Kid=0)[sh.form])
    for size, seed in ((1.0, 21), (.46, 22)):
        r = .0120 * z ** .5 * k * size; i = sprinkle(p, n, r * 1.05, seed); rng = np.random.default_rng(seed); q, m = p[i], n[i]; g = sh.flow(q) + rng.normal(size=(len(q), 3)) * (.20 if seed == 21 else .28); g = unit3(g - m * (g * m).sum(1, keepdims=True)); c = q[:, 0] < .05 * z
        out += [np.concatenate([a, a[c] * (MX if a.ndim > 1 else 1)]) for a in (q, m, g, r[i] * rng.uniform(.85, 1.2, len(q)), rng.uniform(4.0, 7.0, len(q)))]
    return out


def fur(p, n, L, seed, strands):
    """One layer of tufts: height 0..1, how near the root, the single hairs, and a shade for each tuft."""
    i, f1, f2, u, v = cells(p, n, *L); rng = np.random.default_rng(seed); m = max(i.max() + 1, 1); tone, side = rng.normal(0, 1, m)[i], rng.uniform(-.25, .25, m)[i]; u = np.clip(u, -1.6, 1.6); v = v - side * u; w = v / np.clip(1.05 - .45 * np.maximum(u, -.2), .35, 2)          # hairs run together at the tip
    hair = fbm(np.c_[w * strands + i * 3.71, u * .55 + i * 1.37, i * .77], 1.0, 3, .62, seed); dome = np.clip(1 - v ** 2 * .6, 0, 1) * mix(.45, 1, ss(-1.1, .8, u)) * mix(.55, 1, ss(0, .5, f2 - f1)); return dome, ss(-.20, -1.25, u), hair, tone


def marks(sh, p, n):
    """Where the coat is dark and where pale, both 0..1."""
    z, T, Q, h = sh.size, sh.TRUNK, sh.NECK, sh.head_inv(p); y = np.clip(p[:, 1], T[0, 0], T[-1, 0]); at = lambda s: np.interp(y, T[:, 0], T[:, 1] + s * T[:, 3 if s > 0 else 4]); hi, lo = at(1), at(-1); down = (hi - p[:, 2]) / (hi - lo); x = np.abs(p[:, 0]) / z; wob = fbm(p, 16 / z, 4, .55, 91); wob2 = fbm(p, 45 / z, 3, .55, 93); f, b = sh.FORE, sh.HIND
    head = ss(.00, .16, h[:, 1]) * ss(-.58, -.42, h[:, 2]); hind = ss(-.02 * z, .06 * z, p[:, 1]); leg = ss(f["elbow"][2] + .02 * z, f["elbow"][2] - .05 * z, p[:, 2]); ax = unit(np.array([0, *(Q[4, :2] - Q[0, :2])])); up = np.cross(V(1, 0, 0), ax); up = up if up[2] > 0 else -up
    neck = ss(T[1, 0] + .02 * z, Q[1, 0] - .02 * z, p[:, 1] - .6 * np.maximum(p[:, 2] - Q[0, 1], 0)) * (1 - head)
    dark = gauss(x + .004 * wob2, .020 + .010 * ss(.10, .0, down)) * ss(-.25, .45, n[:, 2] * (1 - neck) + neck * (n @ up)) * ss(1.2, .2, down * (1 - neck)) * (1 - head)                                                                                 # line along neck and back
    dark = np.maximum(dark, .62 * (1 - leg) * (1 - neck) * gauss(down - .74 - .05 * wob, .075) * ss(f["elbow"][1] - .01 * z, f["elbow"][1] + .07 * z, p[:, 1]) * ss(b["stifle"][1] + .05 * z, b["stifle"][1] - .04 * z, p[:, 1]))                                               # band along the flank
    knee = np.where(hind > .5, b["hock"][2], f["knee"][2]); shin = ss(knee + .085 * z, knee - .01 * z, p[:, 2] + .012 * z * wob); front = ss(.35, -.45, n[:, 1] + .22 * wob2); dark = np.maximum(dark, shin * front); dark = np.maximum(dark, .55 * leg * (1 - shin) * ss(.1, -.7, n[:, 1] + .2 * wob2) * (1 - hind))                       # fronts of the legs
    pale = (1 - leg) * (1 - neck) * ss(.80, .93, down + .05 * wob) * ss(T[1, 0], T[2, 0], p[:, 1]) * (1 - ss(b["stifle"][1] - .11 * z, b["stifle"][1] - .03 * z, p[:, 1] + .02 * z * wob) * ss(-.15, .35, n[:, 0])); c = np.where(hind > .5, np.interp(p[:, 2], [b["hock"][2], b["stifle"][2]], [b["hock"][0], b["stifle"][0]]), f["elbow"][0]); inner = ss(.15, -.45, n[:, 0] + .15 * wob2) * ss(c + .012 * z, c - .004 * z, np.abs(p[:, 0])) * ss(.62 * T[3, 1] / .594, .52 * T[3, 1] / .594, p[:, 2]); pale = np.maximum(pale, inner * (1 - front * shin * .8))                     # belly and insides of the legs
    pale = np.maximum(pale, .75 * shin * ss(.25, .75, n[:, 1] + .2 * wob2)); rump = ss(.25, .80, n[:, 1] + .12 * wob) * ss(T[-2, 0] - .03 * z, T[-2, 0] + .01 * z, p[:, 1]) * gauss(x, .075) * ss(b["stifle"][2], b["hip"][2], p[:, 2]) * (1 - leg); pale = np.maximum(pale, .9 * rump)                                             # backs of the legs, and around the tail
    tail = ss(sh.TAIL[0, 2] + .015 * z, sh.TAIL[1, 2] + .012 * z, p[:, 2]) * ss(sh.TAIL[0, 1], sh.TAIL[1, 1], p[:, 1]); dark = np.maximum(dark, tail * ss(.4, -.3, n[:, 1])); pale = pale * (1 - tail)
    throat = neck * ss(.15, -.65, n @ up + .2 * wob) + (1 - neck) * (1 - leg) * ss(T[2, 0], T[1, 0], p[:, 1]) * ss(.0, -.5, n[:, 1] + .5 * n[:, 2]); return np.clip(dark, 0, 1), np.clip(pale, 0, 1), head, np.clip(throat, 0, 1), leg, neck


def face(sh, h, n):
    """Marks of the head: dark along the nose and the cheek, pale around the eye, at the muzzle and below."""
    f = sh.along(h[:, 1]); x = np.abs(h[:, 0]) / sh.wide; u = h[:, 2]; w = fbm(h, 7, 4, .55, 95) * .10; e = (h - sh.EYE_C) / sh.eye_r; r = np.sqrt((e @ sh.eye_axes[0] / 1.5) ** 2 + (e @ sh.eye_axes[1] / 1.15) ** 2); near = (e @ sh.EYE_DIR > -1.5)
    dark = .60 * ss(.12, .30, f) * ss(.98, .80, f) * ss(-.14, .02, u + .12 * f + w * .5) + .45 * gauss(x, .045) * ss(.2, .4, f); stripe = gauss(x - np.interp(f, [.40, .62, .80], [.155, .105, .085]) + w * .15, .022) * ss(.36, .46, f) * ss(.80, .68, f); pale = .80 * near * gauss(np.maximum(r - .95, 0), .55) * ss(-.5, .3, e @ sh.eye_axes[1] + .5 * np.abs(e @ sh.eye_axes[0]) + w * 3) + .0 * stripe
    pale = np.maximum(pale, .85 * ss(.76, .90, f + w * .6)); pale = np.maximum(pale, .80 * ss(-.10, -.20, u + .05 * f + w * .6) * ss(.15, .35, f)); return np.clip(dark + .5 * stripe, 0, 1) * (1 - .9 * np.clip(pale, 0, 1)), np.clip(pale, 0, 1)


def coat(sh, p, n):
    """Colours of tips and roots at a place, without the single tufts."""
    k, z = LOOK[sh.form], sh.size; dark, pale, head, throat, leg, neck = marks(sh, p, n); h = sh.head_inv(p); fd, fp = face(sh, h, n); dark, pale = mix(dark, fd, head), mix(pale, fp, head); big = fbm(p, 5 / z, 4, .55, 97); mid = fbm(p, 24 / z, 3, .55, 99)
    dark = np.maximum(dark, k["throat"] * throat * (1 - head)); dark = np.clip(dark * k["marks"] * (1 + .25 * mid), 0, .96); pale = np.clip(pale * (1 + .2 * mid), 0, 1); tip = np.tile(col(*k["tip"]), (len(p), 1)); root = np.tile(col(*k["root"]), (len(p), 1)); tip = tip * (1 + .10 * big + .06 * mid)[:, None] * mix(np.ones(3), col(1.05, .99, .92), ss(-.3, .5, big)[:, None])
    tip = tint(tip, k["pale"], pale); root = tint(root, tuple(np.array(k["pale"]) * .74), pale * .9); tip = tint(tip, k["dark"], dark); root = tint(root, tuple(np.array(k["dark"]) * .72), dark); return tip, root


def body(sh, p, n, L):
    z, k = sh.size, LOOK[sh.form]; h = sh.head_inv(p); N_ = len(p); s = z ** .5 * k["rough"]; wob = np.stack([fbm(p, 120 / z, 3, .55, q) for q in (31, 32, 33)], 1) * .0016 * z ** .5
    d1, r1, f1, t1 = fur(p + wob, n, L[:5], 4, 2.6); d2, r2, f2, t2 = fur(p + wob * .6, n, L[5:], 6, 1.7); tip, root = coat(sh, p, n)
    short = np.maximum(ss(.02, .30, h[:, 1]) * ss(-.60, -.40, h[:, 2]), ss(sh.FORE["elbow"][2], sh.FORE["knee"][2], p[:, 2])); a = mix(1, .26, short); hs = s * a * (.00070 * d1 + .00034 * d2 + .00050 * f1 + .00030 * f2)
    deep = np.clip(.42 + .30 * r1 + .14 * r2 - .18 * (d1 - .5) - .08 * (d2 - .5) - .62 * f1 - .36 * f2, 0, 1) * mix(1, .75, short); cs = mix(tip, root, deep[:, None]) * (1 + .030 * t1 + .018 * t2)[:, None]; ro = .86 + .05 * deep
    dust = ss(.10 * z, .01 * z, p[:, 2]) * .35 * (.7 + .6 * f2); cs = tint(cs, (.47, .40, .32), dust)
    # ---- bare skin of nose and lips
    head = (h[:, 1] > -.5) & (p[:, 2] > sh.FORE["elbow"][2]); f = sh.along(h[:, 1]); q = lambda line: np.min([np.linalg.norm(h - (x + (y - x) * np.clip((h - x) @ (y - x) / ((y - x) @ (y - x)), 0, 1)[:, None]), axis=1) for x, y in zip(line[:-1], line[1:])], 0)
    on = lambda line: sh.head_inv(sh.S.project(sh.head_pt(sh.bend(spline(np.array(line), 6))), 8, maxstep=.01 * z)[0].astype(float)); hole, mouth = on(shape.NOSTRIL[1:]), on(shape.MOUTH); a, b = q(hole), q(mouth); slim = mix(.0125, .0055, ss(0, 1, (h - hole[0]) @ (hole[-1] - hole[0]) / ((hole[-1] - hole[0]) @ (hole[-1] - hole[0])))); w = fbm(h, 26, 3, .55, 45) * .012; muz = head * np.maximum(ss(.050, .022, a + w), ss(.030, .012, b + w) * ss(.74, .84, f)); muz = np.maximum(muz, head * ss(.945, .985, f + w) * ss(-.19, -.16, h[:, 2])); cs = tint(cs, (.255, .205, .190), .80 * muz); ro = mix(ro, .50, muz); hs = hs * (1 - .8 * muz) + .00014 * z * muz * fbm(p, 430 / z, 3, .6, 47)
    ro = mix(ro, .80, head * np.exp(-(a / slim) ** 2)); cs = tint(cs, (.062, .047, .043), head * np.maximum(.95 * np.exp(-(a / slim) ** 2.5), .9 * np.exp(-(b / .0060) ** 4)))
    # ---- eye: amber, with the level slit of a goat
    e_ = (h - sh.EYE_C) / sh.eye_r; ax, ay = sh.eye_axes; e = np.linalg.norm(e_, axis=1); x, y, o = e_ @ ax, e_ @ ay, e_ @ sh.EYE_DIR; ball = (e < 1.006) & (o > .15) & head; near = head & (o > -.2)
    lid = near * gauss(np.maximum(np.hypot(x / 1.05, y / .62) - 1, 0), .17) * ~ball; cs = tint(cs, (.075, .058, .052), .92 * lid); ro = mix(ro, .42, lid)
    g = sh.head_rot().T @ V(0, -1, 0); g = unit(g - sh.EYE_DIR * (g @ sh.EYE_DIR)); sx, sy = e_ @ g, e_ @ np.cross(sh.EYE_DIR, g); rr = np.hypot(x, y) / .78; an = np.arctan2(y, x); spoke = fbm(np.c_[np.cos(an) * 3, np.sin(an) * 3, rr * .8], 2.6, 3, .6, 49); ce = mix(col(*k["iris"][0]), col(*k["iris"][1]), ss(.25, .95, rr)[:, None]) * (1 + .26 * spoke)[:, None]; ce = tint(ce, (.13, .085, .055), ss(.80, 1.05, rr))
    slit = np.abs(sx / .50) ** 3.2 + np.abs(sy / .165) ** 2.6; ce = tint(ce, (.020, .017, .018), ss(1.25, .85, slit)); cs = np.where(ball[:, None], ce, cs); ro = np.where(ball, .07, ro); hs = np.where(ball | (lid > .5), 0, hs); return hs, cs, ro


def ear(sh, p, n, t):
    z = sh.size; a, s = t[:, 0], t[:, 1]; line = fbm(np.c_[a * 26, s * 2.2, a * 0], 1.0, 3, .6, 61); inside = ss(.035, .10, a) * ss(.465, .40, a) * ss(1.0, .80, s); k = LOOK[sh.form]; c = np.tile(col(*k["tip"]) * .86, (len(p), 1)) * (1 + .22 * line)[:, None]; edge = gauss(np.minimum(np.abs(a - .0), np.minimum(np.abs(a - .5), np.abs(a - 1))), .035); c = tint(c, k["dark"], (.45 * edge + .45 * ss(.72, 1, s)) * k["marks"])
    skin = mix(col(.50, .400, .350), col(*k["pale"]), (ss(.10, .45, np.abs(a - .25) * 2 + .25 * line) * .85)[:, None]) * (1 + .16 * line)[:, None]; c = mix(c, skin, (.92 * inside)[:, None]); return .00035 * z * line, c, np.full(len(p), .82)


def hoof(sh, p, n, t):
    z = sh.legs; s = t[:, 1]; ring = fbm(np.c_[s * 7, s * 0, s * 0 + sh.legs], 2, 3, .6, 71) + .4 * fbm(p, 60, 2, .5, 72); fib = fbm(p * [1, 1, .15], 900, 3, .6, 73); c = mix(col(.150, .128, .115), col(.345, .300, .255), (ss(.25, .85, s) * (.6 + .5 * fbm(p, 55, 3, .5, 75)))[:, None]) * (1 + .08 * ring + .20 * fib)[:, None]
    return (.00022 * ring + .00018 * fib) * z, c, np.full(len(p), .58) + .1 * fib


def horn(sh, p, n, t, rings=36):
    """Dark, with the large ridges that the mesh has in front, and growth rings between them."""
    a, s = t[:, 0] * 2 * np.pi, t[:, 1]; z = sh.size; big = {"Buck": 1.0, "Doe": .35, "Kid": .1}[sh.form]; front = ss(-.2, .8, np.sin(a)); wave = .16 * fbm(np.c_[np.cos(a), np.sin(a), s * 9], 1.3, 3, .5, 81); k = s * (rings - 1) + wave * 2; ridge = (.5 + .5 * np.cos(np.pi * (k - 1))) ** 1.6; fine = np.sin(np.pi * k * 3 + 1.2 * np.sin(a + 1)); fade = ss(1.0, .70, s)
    fib = fbm(np.c_[np.cos(a) * 4, np.sin(a) * 4, s * 9], 4, 4, .6, 83); wear = ridge * front * fade * big; c = mix(col(.255, .222, .195), col(.440, .385, .325), np.clip(.30 + .55 * wear + .22 * fine * fade * .5 + .30 * fib, 0, 1)[:, None]); c = tint(c, (.155, .135, .122), .80 * ss(.70, 1.0, s)); c = tint(c, (.19, .155, .13), .6 * ss(.07, .0, s))
    return fade * (.0032 * z * big * ridge * (.35 + .65 * front) + .0007 * z * fine * (.5 + .5 * big)) + .0005 * z * fib, c, .60 + .10 * (1 - ridge) + .06 * fib


def hair(sh, p, n, t, key):
    """The long hair: every lock has its own shade, dark gaps to the next ones, and hairs that run to its tip."""
    z, k = sh.size, LOOK[sh.form]; i = np.floor(t[:, 0] + 1e-4); v = np.clip((t[:, 0] - i - .5) * 2, -1, 1); s = t[:, 1]; rng = np.random.default_rng(len(key)); tone = rng.normal(0, 1, 200)[i.astype(int) % 200]; w = v / np.clip(1.08 - .75 * s, .25, 2); line = fbm(np.c_[w * 4.2 + i * 3.7, s * 1.1 + i * 1.9, i * .6], 1.0, 3, .62, 85); tuft = fbm(np.c_[w * 1.4 + i * 2.1, s * .9, i * .9], 1.0, 2, .5, 87)
    tip, root = coat(sh, p, n); d = dict(throat=max(k["throat"], .25) * .92, crest=.85 * k["marks"], breech=0, tail=.85 * k["marks"], beard=dict(Doe=.45, Buck=.95, Kid=.1)[sh.form])[key]; tip = tint(np.tile(col(*k["tip"]), (len(p), 1)) if key in ("throat", "beard", "crest", "tail") else tip, k["dark"], np.full(len(p), d)); root = tint(np.tile(col(*k["root"]), (len(p), 1)), tuple(np.array(k["dark"]) * .75), np.full(len(p), d))
    a, b = coat(sh, p, n); q = ss(0, .6, s)[:, None]; tip, root = mix(a, tip, q), mix(b, root, q)                                     # it begins in the colour of the coat around it
    if key == "tail": tip, root = tint(tip, k["pale"], .9 * ss(.05, .5, n[:, 1])), tint(root, tuple(np.array(k["pale"]) * .74), .9 * ss(.05, .5, n[:, 1]))      # pale below
    gap = ss(.60, 1.0, np.abs(v)) * ss(.25, .8, s); deep = np.clip(.46 + .08 * gap - .60 * line - .30 * tuft - .22 * ss(.6, 1, s), 0, 1); c = mix(tip, root, deep[:, None]) * (1 + .030 * tone)[:, None]; return z ** .5 * (.0010 * line + .0007 * tuft) * (1 - .85 * ss(.55, 1.0, np.abs(v))), c, np.full(len(p), .90)
