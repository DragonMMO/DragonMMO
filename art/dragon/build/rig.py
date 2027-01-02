"""Skeleton, skinning and poses. Bones are game friendly: one root, deform bones only, .L / .R names."""
import bpy
import numpy as np
from mathutils import Matrix, Vector
from mathutils.kdtree import KDTree
import shape, regions, wings, parts
from shape import V, ARM, LEG, WING, trunk, head_pt, jaw_open
from field import unit

SIDES = (("L", 1.0), ("R", -1.0))
SPINE = [("pelvis", 11.9, 10.6), ("spine_01", 10.6, 9.2), ("spine_02", 9.2, 7.9), ("spine_03", 7.9, 6.6)]
NECK = [(f"neck_{k + 1:02d}", a, b) for k, (a, b) in enumerate(zip((6.6, 5.6, 4.6, 3.5, 2.4, 1.2), (5.6, 4.6, 3.5, 2.4, 1.2, .0)))]
TI = [11.9, 12.8, 13.5, 14.2, 14.9, 15.6, 16.3, 17.1, 18.0, 19.0, 20.0]
TAIL = [(f"tail_{k + 1:02d}", a, b) for k, (a, b) in enumerate(zip(TI[:-1], TI[1:]))]
FSEG = (0, .36, .68, 1.0)


def web_column():
    """Wing grid column that starts at the elbow: the arm membrane gets its own support bones there."""
    C, _, _, v, cols = wings.grid(); cs = [c for c, q in enumerate(cols) if q[0] == 0]
    c = min(cs, key=lambda c: np.linalg.norm(C[0, c] - WING["elbow"]))
    return C, v, c, len(v) // 2


def bone_table():
    """name -> (head, tail, parent, roll reference)."""
    C, _, cw, half = web_column()
    T = {"root": (V(0, 0, 0), V(0, .5, 0), None, V(0, 0, 1))}
    up = V(0, 0, 1); side = V(1, 0, 0)
    par = "root"
    for n, a, b in SPINE: T[n] = (trunk(a)[0], trunk(b)[0], par, up); par = n
    for n, a, b in NECK: T[n] = (trunk(a)[0], trunk(b)[0], par, up); par = n
    T["head"] = (trunk(0)[0], head_pt(V(0, .98, .03)), par, up)
    T["jaw"] = (head_pt(shape.JAW_HINGE), head_pt(jaw_open(V(0, .95, -.10))), "head", up)
    tg = [head_pt(jaw_open(V(0, f, z), shape.JAW_OPEN * .86)) for _, f, z, _ in parts.TONGUE]
    par = "jaw"
    for k, (a, b) in enumerate(((0, 2), (2, 3), (3, 5))): T[f"tongue_{k + 1:02d}"] = (tg[a], tg[b], par, up); par = f"tongue_{k + 1:02d}"
    par = "pelvis"
    for n, a, b in TAIL: T[n] = (trunk(a)[0], trunk(b)[0], par, up); par = n
    toes = {t[0]: t for t in shape.toe_specs()}
    for s, sg in SIDES:
        m = V(sg, 1, 1)
        def add(n, a, b, p, r=side): T[f"{n}.{s}"] = (np.asarray(a) * m, np.asarray(b) * m, p if p in T else f"{p}.{s}", np.asarray(r) * m)
        e = head_pt(shape.EYE_C); d = unit(shape.head_matrix()[0] @ shape.EYE_DIR); add("eye", e, e + d * .10, "head", up)
        a = ARM
        add("clavicle", (.26, -.62, 2.20), a["shoulder"], "spine_03"); add("upperarm", a["shoulder"], a["elbow"], "clavicle"); add("forearm", a["elbow"], a["wrist"], "upperarm")
        add("hand", a["wrist"], a["paw"] + V(0, -.05, 0), "forearm")
        l = LEG
        add("thigh", l["hip"], l["knee"], "pelvis"); add("shin", l["knee"], l["hock"], "thigh"); add("foot", l["hock"], l["foot"] + V(0, -.05, 0), "shin")
        for n, t in toes.items():
            _, b, kk, mm, tip, _ = t; root = "hand" if n[0] == "f" else "foot"
            add(n + "_a", b if "dew" in n else (b + kk) / 2, mm, root); add(n + "_b", mm, tip, n + "_a")
        w = WING; nrm = unit(np.cross(w["elbow"] - w["root"], w["wrist"] - w["elbow"])); nrm = nrm if nrm[2] > 0 else -nrm
        add("wing_shoulder", (.10, -.52, 2.20), w["root"], "spine_03", nrm); add("wing_upper", w["root"], w["elbow"], "wing_shoulder", nrm)
        add("wing_forearm", w["elbow"], w["wrist"], "wing_upper", nrm); add("wing_hand", w["wrist"], w["wrist"] + V(.09, .02, .015), "wing_forearm", nrm)
        add("wing_thumb", w["wrist"] + V(.05, -.10, .045), w["wrist"] + V(.14, -.30, .04), "wing_hand", nrm)
        add("wing_web_01", C[1, cw], C[half, cw], "wing_upper", nrm); add("wing_web_02", C[half, cw], C[-1, cw], "wing_web_01", nrm)
        for i in range(4):
            P = wings.finger(i, np.array(FSEG)); par = "wing_hand"
            for k in range(3): add(f"wing_f{i + 1}_{k + 1:02d}", P[k], P[k + 1], par, nrm); par = f"wing_f{i + 1}_{k + 1:02d}"
    return T


def armature():
    T = bone_table()
    ad = bpy.data.armatures.new("Dragon_Rig"); ob = bpy.data.objects.new("Dragon_Rig", ad); bpy.context.scene.collection.objects.link(ob)
    bpy.context.view_layer.objects.active = ob
    bpy.ops.object.mode_set(mode="EDIT")
    for n, (h, t, p, r) in T.items():
        b = ad.edit_bones.new(n); b.head, b.tail = Vector(h), Vector(t); b.align_roll(Vector(r)); b.use_deform = n != "root"
        if p: b.parent = ad.edit_bones[p]; b.use_connect = bool(np.linalg.norm(np.asarray(T[p][1]) - h) < 1e-4)
    bpy.ops.object.mode_set(mode="OBJECT")
    ad.display_type = "OCTAHEDRAL"; ob.show_in_front = True
    return ob, T


# ---- skinning ------------------------------------------------------------------------------------------
def seg_dist(p, a, b):
    ab = b - a; t = np.clip(((p - a) @ ab) / (ab @ ab), 0, 1)
    return np.linalg.norm(p - a - t[:, None] * ab, axis=1), t


ss = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - a) / (b - a), 0, 1))


def chain_weights(p, pts, soft):
    """Smooth handover along a joint chain. pts: k + 1 joints, soft: blend half-width at each inner joint."""
    k = len(pts) - 1; D = np.stack([seg_dist(p, pts[i], pts[i + 1])[0] for i in range(k)], 1)
    L = np.r_[0, np.cumsum([np.linalg.norm(pts[i + 1] - pts[i]) for i in range(k)])]
    W = np.ones((len(p), k))
    for j in range(1, k):                                       # signed distance to the bisecting plane at the joint
        n = unit(unit(pts[j] - pts[j - 1]) + unit(pts[j + 1] - pts[j])); s = ss(-soft[j - 1], soft[j - 1], (p - pts[j]) @ n)
        near = np.minimum(D[:, j - 1], D[:, j]) <= D.min(1) + 1e-6
        s = np.where(near, s, (D.argmin(1) >= j).astype(float))
        W[:, :j] *= (1 - s)[:, None]; W[:, j:] *= s[:, None]
    return W / np.maximum(W.sum(1, keepdims=True), 1e-9)


def skin_weights(S, v, names, T):
    """Weights from the sculpt's own anatomy: which body group a point belongs to, then position along that chain."""
    ix = {n: i for i, n in enumerate(names)}; W = np.zeros((len(v), len(names)))
    p = np.abs(v) * [1, 0, 0] + v * [0, 1, 1]; left = v[:, 0] >= 0
    D = regions.region_dist(S, p); i, ang, s = regions.trunk_coords(p)
    # body group blend, wide at shoulder and hip, tight at the jaws
    head = np.minimum(D[:, 4], D[:, 5]); G = np.stack([D[:, 0], D[:, 1], D[:, 2], D[:, 3], head], 1)
    soft = np.array([.085, .085, .095, .080, .060]); g = np.exp(-np.maximum(G - G.min(1, keepdims=True), 0) / (soft * .42)); g /= g.sum(1, keepdims=True)
    def put(cols, w, k):                                        # sided names go to the matching side
        for c, n in enumerate(cols):
            if n in ix: W[:, ix[n]] += w[:, c] * k
            else:
                W[left, ix[n + ".L"]] += (w[:, c] * k)[left]; W[~left, ix[n + ".R"]] += (w[:, c] * k)[~left]
    # trunk: bones are intervals on the row index
    rows = [(n, b, a) for n, a, b in reversed(NECK)] + [(n, b, a) for n, a, b in reversed(SPINE)] + TAIL
    cen = np.array([(a + b) / 2 for _, a, b in rows]); w = np.zeros((len(v), len(rows))); x = np.clip(i, cen[0], cen[-1])
    k = np.clip(np.searchsorted(cen, x) - 1, 0, len(cen) - 2); t = ss(0, 1, (x - cen[k]) / (cen[k + 1] - cen[k]))
    w[np.arange(len(v)), k] = 1 - t; w[np.arange(len(v)), k + 1] = t
    put([r[0] for r in rows], w, g[:, 0])
    # legs
    toes = shape.toe_specs(); fields = regions.fields(S)
    for grp, J, bones, sf, pre, root in ((1, [ARM["shoulder"], ARM["elbow"], ARM["wrist"], ARM["paw"] + V(0, -.05, 0)], ["upperarm", "forearm", "hand"], (.11, .055), "f", "hand"),
                                         (2, [LEG["hip"], LEG["knee"], LEG["hock"], LEG["foot"] + V(0, -.05, 0)], ["thigh", "shin", "foot"], (.13, .065), "h", "foot")):
        w = chain_weights(p, J, sf)
        TD = np.stack([np.min([seg_dist(p, t[2], t[3])[0], seg_dist(p, t[3], t[4])[0]], 0) for t in toes if t[0][0] == pre], 1)
        mine = TD.argmin(1); tn = [t for t in toes if t[0][0] == pre]; tw = np.zeros(len(v)); ta = np.zeros(len(v)); tb = np.zeros(len(v))
        for c, t in enumerate(tn):
            m = mine == c; ax = unit(t[3] - t[2]); j0 = t[2] if "dew" not in t[0] else (t[1] + t[2]) / 2
            r = ss(-.055, .045, (p - j0) @ ax) * (TD[:, c] < t[5] * 1.9); q = ss(-.03, .03, (p - t[3]) @ unit(t[4] - t[2]))
            tw[m], ta[m], tb[m] = r[m], (r * (1 - q))[m], (r * q)[m]
        put(bones[:2], w[:, :2], g[:, grp]); put([root], w[:, [2]] * (1 - tw)[:, None], g[:, grp])
        for c, t in enumerate(tn): put([t[0] + "_a", t[0] + "_b"], np.c_[ta, tb] * (mine == c)[:, None] * w[:, [2]], g[:, grp])
    # shoulder blade carries the skin over it
    cl = ss(.42, .10, seg_dist(p, V(.30, -.62, 2.22), ARM["shoulder"])[0]) * .55
    for sd in "LR":
        m = left if sd == "L" else ~left; a, b = ix["upperarm." + sd], ix["clavicle." + sd]; mv = W[m, a] * (cl * ss(-.05, .30, (p - ARM["shoulder"]) @ unit(ARM["shoulder"] - ARM["elbow"]) + .10))[m]
        W[m, a] -= mv; W[m, b] += mv
    # wing arm
    J = [V(.10, -.52, 2.20), WING["root"], WING["elbow"], WING["wrist"], WING["wrist"] + V(.09, .02, .015)]
    w = chain_weights(p, J, (.20, .10, .06)); th0 = WING["wrist"] + V(0, -.02, .02); k = ss(.05, .11, (p - th0) @ unit(V(.13, -.24, .025))) * ss(.36, .30, np.linalg.norm(p - WING["wrist"], axis=1)) * ss(-.02, .02, .07 - seg_dist(p, th0, WING["wrist"] + V(.13, -.26, .045))[0])
    w = w * (1 - k)[:, None] + np.eye(4)[3] * k[:, None]          # the thumb belongs to the hand all the way down
    th = ss(.0, .10, (p - (WING["wrist"] + V(.05, -.10, .045))) @ unit(V(.09, -.20, 0)) + .03) * w[:, 3]
    put(["wing_shoulder", "wing_upper", "wing_forearm"], w[:, :3], g[:, 3]); put(["wing_hand", "wing_thumb"], np.c_[w[:, 3] - th, th], g[:, 3])
    # head and jaw
    h = shape.head_inv(p); c = jaw_open(h, -shape.JAW_OPEN)
    j = ss(-.035, .055, D[:, 4] - D[:, 5]) * ss(-.02, .16, c[:, 1])
    j = np.where(h[:, 1] > .30, (D[:, 5] < D[:, 4]).astype(float), j)
    nk = ss(.12, -.10, h[:, 1]) * .5
    put(["head", "jaw", "neck_06"], np.c_[(1 - j) * (1 - nk), j, (1 - j) * nk], g[:, 4])
    return W / W.sum(1, keepdims=True)


def smooth(W, F, n, it):
    e = np.unique(np.sort(np.vstack([F[:, [0, 1]], F[:, [1, 2]], F[:, [2, 3]], F[:, [3, 0]]]), 1), axis=0); deg = np.maximum(np.bincount(e.ravel(), minlength=n), 1)[:, None]
    for _ in range(it):
        A = np.zeros_like(W); np.add.at(A, e[:, 0], W[e[:, 1]]); np.add.at(A, e[:, 1], W[e[:, 0]]); W = .5 * W + .5 * A / deg
    return W


def wring(W, v, F, ix, far=.95, least=.01):
    """A folded wing turns its upper arm by some 80 degrees around its own length. So the skin takes that turn evenly all the way from the flank to beyond the middle of the arm, as it would if it were stretched between them. The bone of the shoulder makes half of the turn, and carries what is in between."""
    W = W.copy(); e = np.unique(np.sort(np.stack([F, np.roll(F, -1, 1)], 2).reshape(-1, 2), 1), axis=0); e = np.vstack([e, e[:, ::-1]]); along = unit(WING["elbow"] - WING["root"])
    for sd, sg in SIDES:
        arm, out = ([ix[f"{n}.{sd}"] for n in names] for names in (("wing_shoulder", "wing_upper"), ("wing_forearm", "wing_hand", "wing_thumb"))); rest = np.delete(np.arange(W.shape[1]), arm)
        flank = W[:, arm].sum(1) <= least; free = ~flank & ((v * V(sg, 1, 1) - WING["root"]) @ along <= far) & (W[:, out].sum(1) < 1e-3); n = np.flatnonzero(free); at = np.cumsum(free) - 1
        t = (~flank & ~free).astype(float); own = W[:, rest] * (flank & (t == 0))[:, None]             # 0 on the flank and 1 on the arm, and the bones of the flank
        a, b = e[free[e[:, 0]]].T; inner = free[b]; L = np.zeros((len(n), len(n))); known = np.zeros((len(n), 1 + len(rest)))
        np.add.at(L, (at[a], at[a]), 1); np.add.at(L, (at[a[inner]], at[b[inner]]), -1); np.add.at(known, at[a[~inner]], np.c_[t, own][b[~inner]])
        x = np.linalg.solve(L, known); t, own = x[:, 0], x[:, 1:] / np.maximum(x[:, 1:].sum(1, keepdims=True), 1e-9)      # each corner is the mean of those around it
        W[np.ix_(n, rest)] = own * np.maximum(1 - 2 * t, 0)[:, None]; W[n, arm[0]] = 1 - np.abs(2 * t - 1); W[n, arm[1]] = np.maximum(2 * t - 1, 0)
    return W


def limit(W, k=4):
    o = np.argsort(-W, 1)[:, k:]; W = W.copy(); np.put_along_axis(W, o, 0, 1); W[W < .01] = 0
    return W / W.sum(1, keepdims=True)


def assign(ob, W, names, arm):
    for j in np.flatnonzero(W.max(0) > 0):
        g = ob.vertex_groups.new(name=names[j]); col = W[:, j]; idx = np.flatnonzero(col > 0)
        q = np.round(col[idx], 3)
        for val in np.unique(q): g.add(idx[q == val].tolist(), float(val), "REPLACE")
    m = ob.modifiers.new("Armature", "ARMATURE"); m.object = arm; ob.parent = arm


def coords(ob):
    a = np.empty(len(ob.data.vertices) * 3, np.float32); ob.data.vertices.foreach_get("co", a); return a.reshape(-1, 3)


def faces(ob):
    a = np.empty(len(ob.data.loops), np.int32); ob.data.loops.foreach_get("vertex_index", a); return a.reshape(-1, 4)


def bind(S, A):
    arm, T = armature(); names = [n for n in T if n != "root"]; ix = {n: i for i, n in enumerate(names)}
    v = coords(A["skin"]); W = skin_weights(S, v, names, T)
    jaws = np.isin(np.arange(len(names)), [ix["jaw"]]); h = shape.head_inv(v)
    keep = (h[:, 1] > .25) & (np.minimum(regions.region_dist(S, v)[:, 4], regions.region_dist(S, v)[:, 5]) < .02)
    Ws = smooth(W, faces(A["skin"]), len(v), 6); Ws[keep] = W[keep]; W = limit(wring(Ws, v, faces(A["skin"]), ix))
    assign(A["skin"], W, names, arm)
    kd = KDTree(len(v)); [kd.insert(c, i) for i, c in enumerate(v.tolist())]; kd.balance()
    def near(p, k=6): return np.array([W[[i for _, i, _ in kd.find_n(c, k)]].mean(0) for c in np.asarray(p).tolist()])
    # wing sheet: blended between the flank, the arm and the finger chains
    w = wings.build(); info = w["info"]; cols, vv, row, col = info["cols"], info["v"], info["row"], info["col"]; C = info["C"]
    base = np.arange(len(names)); NW = np.zeros((len(vv), len(names)))
    vr = np.linspace(0, 1, C.shape[0]) ** 1.12
    fin = []
    for i in range(4):
        q = np.zeros((len(vr), len(names))); a = ss(.36 - .05, .36 + .05, vr); b = ss(.68 - .05, .68 + .05, vr)
        for k, x in enumerate((1 - a, a * (1 - b), a * b)): q[:, ix[f"wing_f{i + 1}_{k + 1:02d}.L"]] = x
        fin.append(q)
    flank = near(wings.flank_line(vr)); ncol0 = [c for c, q in enumerate(cols) if q[0] == 0]; arm_w = near(C[0, ncol0])
    uu = np.zeros(len(cols))                                    # parameter across each patch, from true positions
    for p_ in range(4):
        cs = [c for c, q in enumerate(cols) if q[0] == p_ and q[1] != "out"]; X = C[C.shape[0] * 2 // 3, cs]; s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(X, axis=0), axis=1))]
        tot = s[-1] if p_ == 3 else s[-1] + np.linalg.norm(C[C.shape[0] * 2 // 3, cs[-1] + 1] - X[-1])
        for c, x in zip(cs, s): uu[c] = x / tot
    _, _, cw, half = web_column(); uw = uu[cw]; web = np.zeros((len(vr), len(names))); s2 = ss(half - 4, half + 4, np.arange(len(vr)))
    web[:, ix["wing_web_01.L"]] = 1 - s2; web[:, ix["wing_web_02.L"]] = s2
    for c, (p_, kind, f, x) in enumerate(cols):
        m = col == c; r = row[m]; u = uu[c]
        if kind == "f": q = fin[f][r]
        elif kind == "out": q = fin[3][r]
        elif p_ == 0:
            t = vr[r]; k = ss(0, 1, u / uw) if u < uw else ss(0, 1, (u - uw) / (1 - uw)); left, right = (flank[r], web[r]) if u < uw else (web[r], fin[0][r])
            hold = np.exp(-(t / .13) ** 1.5)[:, None] * (1 if u < uw else 1 - k ** 4)      # skin next to the arm follows the arm
            q = hold * arm_w[ncol0.index(c)] + (1 - hold) * ((1 - k) * left + k * right)
        else: q = (1 - u) * fin[p_ - 1][r] + u * fin[p_][r]
        NW[m] = q
    swap = np.array([ix[n[:-2] + ".R"] if n.endswith(".L") else ix[n[:-2] + ".L"] if n.endswith(".R") else i for i, n in enumerate(names)])
    assign(A["wing"], limit(np.vstack([NW, NW[:, swap]]), 4), names, arm)
    # hard parts ride rigidly on what they grow out of
    H = A["hard_info"]; hv = coords(A["hard"]); HW = np.zeros((len(hv), len(names)))
    for j, (n, b) in enumerate(zip(H["names"], H["bones"])):
        for sd in (0, 1):
            m = (H["vid"] == j) & (H["side"] == sd)
            if not m.any(): continue
            suf = ".LR"[1 + sd] and ("." + "LR"[sd])
            if n.startswith("spine"): q = near(hv[m][:8].mean(0, keepdims=True), 8)[0]; q = limit(q[None], 3)[0]
            else:
                q = np.zeros(len(names)); k = b if b in ix else (b + "_b" + suf) if (b + "_b" + suf) in ix else ("wing_thumb" + suf) if b == "thumb" else f"wing_f{int(b[-1]) + 1}_03{suf}" if b.startswith("wingtip") else None
                q[ix[k]] = 1
            HW[m] = q
    assign(A["hard"], HW, names, arm)
    t = regions_t = np.linspace(0, 1, 19).repeat(14); a, b = ss(.36, .52, t), ss(.60, .76, t)
    TW = np.zeros((len(t), len(names)))
    for k, x in enumerate((1 - a, a * (1 - b), a * b)): TW[:, ix[f"tongue_{k + 1:02d}"]] = x
    assign(A["tongue"], TW, names, arm)
    for e, sd in zip(A["eyes"], "LR"):
        q = np.zeros((len(e.data.vertices), len(names))); q[:, ix["eye." + sd]] = 1; assign(e, q, names, arm)
    A["arm"], A["bones"] = arm, T
    return A


# ---- posing: every call works in world space, parents first ---------------------------------------------
class Pose:
    def __init__(self, arm):
        self.arm = arm
        for b in arm.pose.bones: b.rotation_mode = "QUATERNION"; b.matrix_basis = Matrix()
        self.up()

    def up(self): bpy.context.view_layer.update()

    def turn(self, name, axis, deg):
        b = self.arm.pose.bones[name]; h = b.head.copy()
        b.matrix = Matrix.Translation(h) @ Matrix.Rotation(np.radians(deg), 4, Vector(axis)) @ Matrix.Translation(-h) @ b.matrix; self.up()

    def pitch(self, name, deg): self.turn(name, (1, 0, 0), deg)     # positive lifts something that points forward (-Y)... see use
    def yaw(self, name, deg): self.turn(name, (0, 0, 1), deg)

    def aim(self, name, direction, normal=None):
        """Point a bone along direction; its roll axis (local Z) follows normal."""
        b = self.arm.pose.bones[name]; y = Vector(direction).normalized(); z = Vector(normal) if normal is not None else b.z_axis.copy()
        z = (z - y * z.dot(y)).normalized(); x = y.cross(z)
        b.matrix = Matrix.Translation(b.head.copy()) @ Matrix((x, y, z)).transposed().to_4x4(); self.up()

    def swing(self, name, direction):
        """Point a bone along direction by the shortest turn, keeping its roll."""
        b = self.arm.pose.bones[name]; h = b.head.copy(); q = b.y_axis.rotation_difference(Vector(direction).normalized())
        b.matrix = Matrix.Translation(h) @ q.to_matrix().to_4x4() @ Matrix.Translation(-h) @ b.matrix; self.up()

    def move(self, name, off):
        b = self.arm.pose.bones[name]; b.matrix = Matrix.Translation(Vector(off)) @ b.matrix; self.up()

    def leg(self, upper, lower, foot, target, pole, foot_dir=None):
        """Two-bone reach: put the end of `lower` on target, bending towards pole."""
        B = self.arm.pose.bones; a = B[upper].head.copy(); L1, L2 = B[upper].length, B[lower].length; t = Vector(target)
        keep = B[foot].matrix.to_3x3().copy(); d = t - a; r = min(max(d.length, abs(L1 - L2) + 1e-3), (L1 + L2) * .999); d.normalize()
        p = Vector(pole) - d * Vector(pole).dot(d); p.normalize(); c = (L1 * L1 + r * r - L2 * L2) / (2 * L1 * r)
        k = a + d * (L1 * c) + p * (L1 * np.sqrt(max(0, 1 - c * c)))
        self.aim(upper, k - a, B[upper].z_axis); self.aim(lower, a + d * r - k, B[lower].z_axis)
        m = keep.to_4x4() if foot_dir is None else foot_dir @ keep.to_4x4(); b = B[foot]; b.matrix = Matrix.Translation(b.head.copy()) @ m; self.up()

    def shoulders(self):
        """Each wing_shoulder takes half the turn of its arm, around the same joint, as in the game. See `wring`."""
        B = self.arm.pose.bones; turned = lambda b: (b.matrix @ b.bone.matrix_local.inverted()).to_quaternion()
        for sd, _ in SIDES:
            a, b = B[f"wing_upper.{sd}"], B[f"wing_shoulder.{sd}"]; keep = a.matrix.copy(); q = turned(B["spine_03"]).slerp(turned(a), .5)
            b.matrix = Matrix.Translation(keep.to_translation()) @ q.to_matrix().to_4x4() @ Matrix.Translation(-a.bone.head_local) @ b.bone.matrix_local; self.up(); a.matrix = keep; self.up()
