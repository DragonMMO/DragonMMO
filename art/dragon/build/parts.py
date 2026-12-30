"""Hard parts: horns, spines, claws, teeth, eyes, tongue. Every part is a loft with (around, along) UVs so a dense
version with ridges bakes straight onto the light one."""
import numpy as np
from field import spline, unit, rot_from
import shape
from shape import V, head_pt, jaw_open, trunk, on_trunk

MX = np.array([-1.0, 1, 1])


def loft(rows, seg=8, rings=8, aspect=1.0, side=(1, 0, 0), disp=None, base_cap=False):
    """rows (x, y, z, r). aspect scales the radius along `side`. disp(theta, t) -> radius multiplier."""
    P = spline(rows, 12)
    d = np.r_[0, np.cumsum(np.linalg.norm(np.diff(P[:, :3], axis=0), axis=1))]
    t = np.linspace(0, 1, rings + 1) * d[-1]
    Q = np.array([np.interp(t, d, P[:, c]) for c in range(4)]).T
    tan = np.gradient(Q[:, :3], axis=0)
    th = np.linspace(0, 2 * np.pi, seg + 1)
    vs, uv = [], []
    s0 = unit(side)
    for i in range(rings + 1):
        f = unit(tan[i]); a = unit(s0 - f * (s0 @ f)); b = np.cross(f, a)
        r = max(Q[i, 3], 1e-4)
        m = np.ones(seg + 1) if disp is None else disp(th, i / rings)
        vs.append(Q[i, :3] + r * m[:, None] * (np.cos(th)[:, None] * a * aspect + np.sin(th)[:, None] * b))
        uv.append(np.c_[th / (2 * np.pi), np.full(seg + 1, i / rings)])
    vs, uv = np.array(vs), np.vstack(uv)
    # weld the seam: geometry uses seg columns, UVs keep seg + 1
    v = vs[:, :seg].reshape(-1, 3)
    f, fu = [], []
    for i in range(rings):
        for j in range(seg):
            k = (j + 1) % seg
            f.append((i * seg + j, i * seg + k, (i + 1) * seg + k, (i + 1) * seg + j))
            fu.append((i * (seg + 1) + j, i * (seg + 1) + j + 1, (i + 1) * (seg + 1) + j + 1, (i + 1) * (seg + 1) + j))
    f, fu = np.array(f), np.array(fu)
    if np.dot(np.cross(v[f[0, 1]] - v[f[0, 0]], v[f[0, 3]] - v[f[0, 0]]), v[f[0, 0]] - Q[0, :3]) < 0:
        f, fu = f[:, ::-1], fu[:, ::-1]
    return dict(v=v, f=f, uv=uv[fu], t=np.repeat(np.linspace(0, 1, rings + 1), seg), rings=rings, seg=seg)


def mirror(p):
    q = dict(p)
    q["v"] = p["v"] * MX
    q["f"] = p["f"][:, ::-1]
    q["uv"] = p["uv"][:, ::-1]
    return q


def rng_disp(seed, rings, depth, long=.03, tipfade=True):
    """Horn growth rings + long fibres."""
    r = np.random.default_rng(seed)
    ph = r.uniform(0, 6.28, 6)
    def f(th, t):
        fade = ((1 - t) ** .6 if tipfade else 1) * np.clip((t - .02) / .10, 0, 1)
        w = t * rings * 2 * np.pi + .5 * np.sin(th + ph[0]) + .35 * np.sin(2 * th + ph[1]) + 1.2 * np.sin(5 * t + ph[4])
        ring = (np.abs(np.sin(w / 2)) ** .55 - .72)
        fib = np.sin(9 * th + ph[2] + 2 * t) * .5 + np.sin(17 * th + ph[3] - 3 * t) * .5
        return 1 + fade * (depth * ring + long * .4 * fib)
    return f


HORNS = {  # head-local rows (x, forward, up, r); rings, seg, ridge count, ridge depth
    "horn_main": ([(.110, .085, .222, .056), (.128, -.03, .262, .054), (.160, -.19, .296, .046), (.184, -.36, .316, .036), (.192, -.51, .356, .024), (.180, -.62, .425, .011), (.168, -.665, .475, .001)], 26, 14, 17, .13),
    "horn_side": ([(.165, .020, .100, .035), (.215, -.07, .112, .032), (.252, -.18, .124, .022), (.268, -.28, .160, .010), (.268, -.325, .192, .001)], 14, 10, 9, .11),
    "horn_cheek": ([(.172, .020, -.018, .029), (.212, -.05, -.034, .026), (.238, -.13, -.040, .015), (.246, -.20, -.026, .001)], 10, 8, 6, .09),
}


def small_spikes():
    """(name, head-local rows, on_jaw)."""
    out = []
    B = spline([(.112, .500, .176), (.146, .430, .206), (.162, .345, .220), (.158, .250, .226)], 10)
    for i, u in enumerate((.10, .36, .62, .90)):
        p = B[int(u * (len(B) - 1))]; L = (.040, .054, .066, .076)[i]
        o = V(.40, -.62, .68); r = L * .30
        out.append((f"brow{i}", [(*(p - o * r * .7), r), (*(p + o * L * .45 + V(0, -.1, 0) * L), r * .66), (*(p + o * L + V(0, -.34, .10) * L), .0006)], False))
    out.append(("nose0", [(0, .835, .112, .026), (0, .815, .150, .017), (0, .782, .186, .0008)], False))
    out.append(("nose1", [(0, .745, .122, .018), (0, .730, .148, .011), (0, .706, .170, .0006)], False))
    J = spline([(.150, .03, -.110), (.150, .12, -.150), (.138, .24, -.176), (.116, .38, -.172), (.094, .54, -.146)], 10)
    for i, u in enumerate((.02, .22, .44, .66, .88)):
        p = J[int(u * (len(J) - 1))]; L = (.115, .098, .080, .060, .044)[i]; r = L * .235
        o = unit(V(.62, -.62, -.42))
        out.append((f"jaw{i}", [(*jaw_open(p - o * r * .9), r), (*jaw_open(p + o * L * .5), r * .70), (*jaw_open(p + o * L + V(0, -.30, .12) * L), .0006)], True))
    out.append(("chin0", [(*jaw_open(V(.024, .880, -.128)), .016), (*jaw_open(V(.029, .862, -.162)), .011), (*jaw_open(V(.031, .828, -.188)), .0006)], True))
    out.append(("chin1", [(*jaw_open(V(.036, .780, -.130)), .015), (*jaw_open(V(.042, .760, -.160)), .010), (*jaw_open(V(.044, .728, -.180)), .0006)], True))
    return out


def teeth():
    out = []
    def row(curve, n, f0, f1, inset, drop, sgn, jaw, big, base):
        s = np.linspace(0, 1, n)
        ys = f0 + (f1 - f0) * s ** .92
        for i, y in enumerate(ys):
            j = np.argmin(np.abs(curve[:, 1] - y)) if y < .93 else None
            c = V(*[np.interp(y, curve[:, 1], curve[:, k]) for k in range(3)])
            L = base * (.62 + .38 * np.sin(i * 2.4) ** 2) * (.70 + .30 * np.sin(np.pi * min(1, s[i] * 1.05)))
            for yy, m in big:
                L = max(L, m * np.exp(-((y - yy) / .020) ** 2))
            r = L * .200 + .0026
            out_dir = unit(V(.22, .10 + .5 * max(0, (y - .88) / .1), 0))
            p = V(c[0] * inset, c[1] - .004, c[2] + drop * sgn)
            rows = [(*(p + V(0, 0, sgn * L * .30)), r * .95), (*p, r), (*(p + out_dir * L * .10 + V(0, 0, -sgn * L * .48)), r * .74), (*(p + out_dir * L * .02 + V(0, -L * .20, -sgn * L * 1.0)), .0005)]
            if jaw:
                rows = [(*jaw_open(V(*q[:3])), q[3]) for q in rows]
            out.append((f"tooth_{'l' if jaw else 'u'}{i}", rows, jaw))
    row(shape.lip_curve(), 15, .335, .965, .82, .006, 1, False, ((.865, .105), (.800, .078), (.600, .070), (.655, .074)), .054)
    row(shape.jaw_curve(), 14, .350, .935, .81, .004, -1, True, ((.900, .092), (.735, .072), (.690, .064)), .047)
    return out


def spine_rows():
    """Dorsal spines, skull to tail tip."""
    idx = np.linspace(0, len(shape.TRUNK) - 1, 2000)
    P = np.array([trunk(i)[0] for i in idx])
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))]
    out, x, k = [], .10, 0
    while x < s[-1] - .05:
        i = np.interp(x, s, idx)
        c, n, (rx, rt, rb), t = trunk(i)
        h = np.interp(i, [0, 1, 3, 5, 7, 9, 11, 13, 16, 18, 20], [.13, .19, .235, .20, .150, .150, .185, .175, .120, .080, .03])
        h *= 1 + .10 * np.sin(k * 2.1) + (.0 if k % 2 else -.10)
        r = h * .40
        p = c + n * (rt * 1.01)
        rows = [(*(p - n * h * .30), r * 1.05), (*(p + n * h * .08), r), (*(p + n * h * .52 + t * h * .22), r * .56), (*(p + n * h * .86 + t * h * .62), r * .20), (*(p + n * h * .98 + t * h * .92), .0007)]
        out.append((f"spine{k}", rows, i))
        x += h * .74 + .022
        k += 1
    return out


def claws():
    out = []
    for name, b, kk, m, t, r in shape.toe_specs():
        d = unit((t - m) * V(1, 1, 0)); f = 1.0 if "dew" not in name else .72
        L = (.185 if name[0] == "h" else .170) * f
        R = r * .60
        z0 = t[2]
        rows = [(*(t - d * .035 + V(0, 0, .016)), R * .86), (*(t + d * L * .16 + V(0, 0, .022 * f)), R * .84), (*(t + d * L * .48 + V(0, 0, .012 * f)), R * .62),
                (*(t + d * L * .80 + V(0, 0, -.020 * f)), R * .33), (*(t + d * L * 1.0 + V(0, 0, -min(.062, z0 - .004) if "dew" not in name else -.05)), .0008)]
        out.append((name, rows))
    w = shape.WING["wrist"]
    out.append(("thumb", [(*(w + V(.122, -.235, .055)), .026), (*(w + V(.140, -.300, .040)), .025), (*(w + V(.150, -.375, -.005)), .015), (*(w + V(.146, -.420, -.070)), .0006)]))
    return out


def eye(side=1, seg=48, rings=24):
    """Eyeball with a pole on the gaze axis, UV = polar map around the pupil."""
    R, _, s = shape.head_matrix()
    c = head_pt(shape.EYE_C); d = unit(R @ shape.EYE_DIR); r = shape.EYE_R * s * .995
    a = rot_from(d)
    ph = np.linspace(0, np.pi, rings + 1)[1:-1]
    th = np.linspace(0, 2 * np.pi, seg, endpoint=False)
    bulge = lambda p: 1 + .10 * np.exp(-(p / .42) ** 2)
    v = [c + d * r * bulge(0)]
    for p in ph:
        for t in th:
            v.append(c + r * bulge(p) * (np.cos(p) * d + np.sin(p) * (np.cos(t) * a[0] + np.sin(t) * a[2])))
    v.append(c - d * r)
    v = np.array(v); n = len(ph); f = []
    for j in range(seg):
        k = (j + 1) % seg
        f.append((0, 1 + j, 1 + k))
        for i in range(n - 1):
            f.append((1 + i * seg + j, 1 + (i + 1) * seg + j, 1 + (i + 1) * seg + k, 1 + i * seg + k))
        f.append((len(v) - 1, 1 + (n - 1) * seg + k, 1 + (n - 1) * seg + j))
    q = (v - c) @ np.array([a[0], a[2], d]).T
    pol = np.arctan2(np.hypot(q[:, 0], q[:, 1]), q[:, 2]) / np.pi
    az = np.arctan2(q[:, 1], q[:, 0])
    uvv = np.c_[.5 + .5 * pol * np.cos(az), .5 + .5 * pol * np.sin(az)]
    g = v[f[0][1]] - v[f[0][0]]; h = v[f[0][2]] - v[f[0][0]]
    flip = np.dot(np.cross(g, h), d) < 0
    if side < 0:
        v = v * MX; flip = not flip
    if flip:
        f = [q[::-1] for q in f]
    return dict(v=v, f=f, uvv=uvv)


TONGUE = [(0, .20, -.105, .052), (0, .34, -.088, .058), (0, .50, -.074, .054), (0, .66, -.060, .044), (0, .78, -.050, .028), (0, .845, -.050, .006)]


def tongue(seg=14, rings=18):
    rows = [(*head_pt(jaw_open(V(*q[:3]), shape.JAW_OPEN * .86)), q[3] * shape.HEAD_S) for q in TONGUE]
    groove = lambda th, t: 1 - .24 * np.exp(-((np.angle(np.exp(1j * (th - np.pi * 1.5)))) / .35) ** 2) * (1 - t * .5)
    p = loft(rows, seg, rings, disp=groove)
    c = np.interp(p["t"], np.linspace(0, 1, 40), np.arange(40)) * 0
    P = spline(rows, 12); d = np.r_[0, np.cumsum(np.linalg.norm(np.diff(P[:, :3], axis=0), axis=1))]; d /= d[-1]
    cen = np.array([np.interp(p["t"], d, P[:, k]) for k in range(3)]).T
    R, _, s = shape.head_matrix(); up = unit(R @ jaw_open(V(0, .055, .955)) - R @ jaw_open(V(0, .055, -.045)))
    q = p["v"] - cen
    p["v"] = p["v"] - np.outer(q @ up, up) * .62      # flatten
    return p


def all_parts(hi=False):
    """List of (name, part dict, bone key, material key)."""
    out = []
    m = 3 if hi else 1
    s = shape.HEAD_S
    H = lambda rows: [(*head_pt(V(*q[:3])), q[3] * s) for q in rows]
    def both(name, p, bone, mat):
        out.append((name + ".L", p, bone + ".L" if bone.endswith(("_",)) else bone, mat)); out.append((name + ".R", mirror(p), bone, mat))
    for i, (n, (rows, rings, seg, nr, dep)) in enumerate(HORNS.items()):
        both(n, loft(H(rows), seg * m, rings * (6 if hi else 1), disp=rng_disp(i, nr, dep) if hi else None), "head", "horn")
    for i, (n, rows, jaw) in enumerate(small_spikes()):
        p = loft(H(rows), 7 * m, 5 * m, disp=rng_disp(20 + i, 5, .06) if hi else None)
        if abs(rows[0][0]) < 1e-6: out.append((n, p, "head", "horn"))
        else: both(n, p, "jaw" if jaw else "head", "horn")
    for n, rows, jaw in teeth():
        both(n, loft(H(rows), 6 * m, 4 * m), "jaw" if jaw else "head", "tooth")
    for i, (n, rows, idx) in enumerate(spine_rows()):
        out.append((n, loft(rows, 8 * m, 6 * m, aspect=.34, disp=rng_disp(50 + i, 6, .07, .06) if hi else None), ("trunk", idx), "spine"))
    for i, (n, rows) in enumerate(claws()):
        both(n, loft(rows, 8 * m, 7 * m, aspect=.78, side=(0, 0, 1) if False else (1, 0, 0), disp=rng_disp(200 + i, 7, .035, .05) if hi else None), n, "claw")
    return out


def preview(S):
    import stage
    mats = {"horn": stage.clay("horn", (.10, .085, .07), .4), "tooth": stage.clay("tooth", (.75, .68, .52), .3), "spine": stage.clay("spine", (.14, .13, .10), .45), "claw": stage.clay("claw", (.05, .045, .04), .3)}
    for n, p, b, m in all_parts(hi=True):
        stage.mesh(n, p["v"], p["f"], mat=mats[m])
    em = stage.clay("eye", (.6, .35, .03), .08)
    for sd in (1, -1):
        e = eye(sd); stage.mesh("eye", e["v"], e["f"], mat=em)
    t = tongue(28, 40); stage.mesh("tongue", t["v"], t["f"], mat=stage.clay("tongue", (.45, .10, .10), .35))

import forms  # noqa: E402  the hatchling and the female replace what differs, when DRAGON_FORM says so
forms.swap(globals(), "hard")
