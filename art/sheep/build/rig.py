"""Skeleton, skin weights and poses. Bones are game friendly: one root, only bones that deform, .L and .R names, the same on every form."""
from common import *  # noqa: F403
import bpy, shape
from mathutils import Matrix, Vector


def bones(sh):
    """name -> (head, tail, parent, roll reference)."""
    z = sh.size; T = {"root": (V(0, 0, 0), V(0, .2 * z, 0), None, V(0, 0, 1))}; up, side = V(0, 0, 1), V(1, 0, 0); tr = lambda R, i: V(0, *[np.interp(i, np.arange(len(R)), R[:, k]) for k in (0, 1)])
    par = "root"
    for n, a, b in (("pelvis", 5.6, 4.2), ("spine_01", 4.2, 3.0), ("spine_02", 3.0, 1.9), ("spine_03", 1.9, .9)): T[n] = (tr(sh.TRUNK, a) + up * .04 * z, tr(sh.TRUNK, b) + up * .04 * z, par, up); par = n
    N3 = [T["spine_03"][1], tr(sh.NECK, 1.0), tr(sh.NECK, 2.2), sh.head_pt(V(0, -.02, .02))]
    for k in range(3): T[f"neck_{k + 1:02d}"] = (N3[k], N3[k + 1], par, up); par = f"neck_{k + 1:02d}"
    b = lambda *p: sh.head_pt(sh.bend(V(*p))); T["head"] = (N3[3], b(0, .95, -.08), par, up); T["jaw"] = (b(0, .10, -.10), b(0, .88, -.19), "head", up); t = sh.TAIL
    T["tail_01"] = (V(0, *t[0][1:]) - V(0, .02, 0) * z, V(0, *t[1][1:]), "pelvis", up); T["tail_02"] = (V(0, *t[1][1:]), V(0, *t[3][1:]), "tail_01", up)
    for s, sg in (("L", 1), ("R", -1)):
        m = V(sg, 1, 1)
        def add(n, a, c, p, r=side): T[f"{n}.{s}"] = (a * m, c * m, p if p in T else f"{p}.{s}", r * m)
        e = sh.bend(V(.150, -.005, .075)); add("ear", sh.head_pt(e), sh.head_pt(e + unit(V(.95, -.10, -.02)) * .45), "head", up); f, h = sh.FORE, sh.HIND
        add("clavicle", f["shoulder"] + V(-.045, .115, .165) * z, f["shoulder"], "spine_03"); add("upperarm", f["shoulder"], f["elbow"], "clavicle"); add("forearm", f["elbow"], f["knee"], "upperarm"); add("hand", f["knee"], f["fetlock"], "forearm"); add("hoof_f", f["fetlock"], f["hoof"] * V(1, 1, 0) + V(0, -.012, .006) * z, "hand")
        add("thigh", h["hip"], h["stifle"], "pelvis"); add("shin", h["stifle"], h["hock"], "thigh"); add("foot", h["hock"], h["fetlock"], "shin"); add("hoof_h", h["fetlock"], h["hoof"] * V(1, 1, 0) + V(0, -.012, .006) * z, "foot")
    return T


def armature(sh, name="Sheep_Rig"):
    """Joints sit where this form has them. Every bone keeps the direction it has on the ewe, because shapes only blend between equal rotations at rest."""
    T, E = bones(sh), bones(shape.Sheep("Ewe", lumps=False)); ad = bpy.data.armatures.new(name); ob = bpy.data.objects.new(name, ad); bpy.context.scene.collection.objects.link(ob); bpy.context.view_layer.objects.active = ob; bpy.ops.object.mode_set(mode="EDIT")
    for n, (h, t, p, _) in T.items():
        b = ad.edit_bones.new(n); b.head, b.tail = Vector(h), Vector(h + unit(E[n][1] - E[n][0]) * np.linalg.norm(t - h)); b.align_roll(Vector(E[n][3])); b.use_deform = n != "root"
        if p: b.parent = ad.edit_bones[p]
    bpy.ops.object.mode_set(mode="OBJECT"); ob.show_in_front = True; return ob, T


# ---- skin -------------------------------------------------------------------------------------------------------------------
def along(p, pts, soft):
    """Smooth handover along a chain of joints: one column for each stretch."""
    k = len(pts) - 1; W = np.ones((len(p), k))
    for j in range(1, k): n = unit(unit(pts[j] - pts[j - 1]) + unit(pts[j + 1] - pts[j])); s = ss(-soft[j - 1], soft[j - 1], (p - pts[j]) @ n); W[:, :j] *= (1 - s)[:, None]; W[:, j:] *= s[:, None]
    return W / np.maximum(W.sum(1, keepdims=True), 1e-9)


def reach(p, a, b):
    ab = b - a; t = np.clip((p - a) @ ab / (ab @ ab), 0, 1); return np.linalg.norm(p - a - t[:, None] * ab, axis=1)


def weights(sh, d, names):
    """Left half. Worked out on the ewe, and the same on every form."""
    T = bones(sh); v = d["Ewe"].astype(float); nb = int(d["nbody"]); p = v[:nb]; ix = {n: i for i, n in enumerate(names)}; W = np.zeros((len(v), len(names)))
    def put(cols, w, k):
        for c, n in enumerate(cols): W[:nb, ix[n if n in ix else n + ".L"]] += w[:, c] * k
    # trunk, neck and head as one chain
    chain = ["pelvis", "spine_01", "spine_02", "spine_03", "neck_01", "neck_02", "neck_03"]; J = [T[n][0] for n in chain] + [T["neck_03"][1], T["head"][1]]; tr = along(p, J, [.07, .07, .07, .07, .06, .045, .035]); h = sh.head_inv(p)
    hd = ss(-.10, .16, h[:, 1] - .35 * np.maximum(-h[:, 2] - .15, 0)) * ss(-.62, -.42, h[:, 2]); tr[:, :7] *= (1 - hd)[:, None]; tr[:, 7] = tr[:, 7] * (1 - hd) + hd; far = np.where((h[:, 1] < -.05) | (h[:, 2] < -.6), 0, 1); tr[:, 6] += tr[:, 7] * (1 - far) * (1 - hd); tr[:, 7] *= 1 - (1 - far) * (1 - hd)
    tr /= tr.sum(1, keepdims=True); f, q = sh.FORE, sh.HIND
    # legs: how much a point belongs to one falls off into the trunk
    fj = [f["shoulder"], f["elbow"], f["knee"], f["fetlock"], T["hoof_f.L"][1]]; hj = [q["hip"], q["stifle"], q["hock"], q["fetlock"], T["hoof_h.L"][1]]
    def limb(J, r): D = np.stack([reach(p, a, b) / x for a, b, x in zip(J[:-1], J[1:], r)], 1).min(1); return D
    A, B = limb(fj, (.105, .085, .06, .06)), limb(hj, (.150, .120, .07, .07)); wide = np.interp(p[:, 2], [.28, .36, .50, .62], [1, .96, .55, .0]); widh = np.interp(p[:, 2], [.28, .38, .55, .70], [1, .97, .62, .0]); x = ss(-.005, .035, p[:, 0])
    ga = np.where(p[:, 1] < .02, 1, 0) * np.where(p[:, 2] < .27, 1.0, ss(1.55, .75, A) * wide * x); gb = np.where(p[:, 1] >= .02, 1, 0) * np.where(p[:, 2] < .25, 1.0, ss(1.50, .70, B) * widh * x); tl = ss(.004, .030, p[:, 1] - np.interp(p[:, 2], [.42, .50, .58, .70], [.470, .505, .512, .500])) * ss(.10, .055, np.abs(p[:, 0])) * ss(.72, .66, p[:, 2]) * (p[:, 2] > .38); gb *= 1 - tl; body = np.clip(1 - ga - gb - tl, 0, 1)
    put(chain + ["head"], tr, body); put(["upperarm", "forearm", "hand", "hoof_f"], along(p, fj, [.045, .028, .016]), ga); put(["thigh", "shin", "foot", "hoof_h"], along(p, hj, [.060, .032, .016]), gb); put(["tail_01", "tail_02"], along(p, [T["tail_01"][0], T["tail_02"][0], T["tail_02"][1]], [.03]), tl)
    cl = ss(.17, .05, reach(p, *T["clavicle.L"][:2])) * .45 * x; mv = W[:nb, ix["spine_03"]] * cl; W[:nb, ix["spine_03"]] -= mv; W[:nb, ix["clavicle.L"]] += mv      # the shoulder blade slides under the fleece
    jaw = ss(.0, -.045, h[:, 2] - np.interp(h[:, 1], [.0, .25, .63, .80, .90, 1.0], [-.20, -.12, -.118, -.150, -.166, -.168])) * ss(.08, .34, h[:, 1]) * (h[:, 2] > -.45); mv = W[:nb, ix["head"]] * jaw; W[:nb, ix["head"]] -= mv; W[:nb, ix["jaw"]] += mv
    W[:nb] /= np.maximum(W[:nb].sum(1, keepdims=True), 1e-9); e = edges(d["f"][d["part"] == 0]); W[:nb] = np.where((h[:, 1] > .5)[:, None] & (h[:, 2] > -.5)[:, None], spread(W[:nb], e, 1), spread(W[:nb], e, 5))
    for i, n in enumerate(d["name"]):                           # ears, hooves and horns ride on one bone
        if i: W[d["vpart"] == i, ix[{"ear": "ear.L", "horn": "head"}.get(str(n)) or ("hoof_f.L" if i in (2, 3) else "hoof_h.L")]] = 1
    m = d["vpart"] == 1; t = (v[m] - T["ear.L"][0]) @ unit(T["ear.L"][1] - T["ear.L"][0]); k = ss(-.005, .03, t); W[m] = 0; W[m, ix["ear.L"]] = k; W[m, ix["head"]] = 1 - k
    o = np.argsort(-W, 1)[:, 4:]; np.put_along_axis(W, o, 0, 1); W[W < .012] = 0; return W / W.sum(1, keepdims=True)


def bind(ob, info, sh, W, names):
    """Mirrors the weights to the right half and hangs the mesh on a new skeleton."""
    arm, T = armature(sh); swap = np.array([names.index(n[:-2] + (".R" if n.endswith(".L") else ".L")) if n[-2:] in (".L", ".R") else i for i, n in enumerate(names)]); w = W[info["src"]]; r = info["side"] < 0; w[r] = w[r][:, swap]; mid = np.abs(info["v"][:, 0]) < 1e-9; w[mid] = (w[mid] + w[mid][:, swap]) / 2
    o = np.argsort(-w, 1)[:, 4:]; np.put_along_axis(w, o, 0, 1); w /= w.sum(1, keepdims=True)
    for j in np.flatnonzero(w.max(0) > 0):
        g = ob.vertex_groups.new(name=names[j]); i = np.flatnonzero(w[:, j] > 0); q = np.round(w[i, j], 3)
        for x in np.unique(q): g.add(i[q == x].tolist(), float(x), "REPLACE")
    m = ob.modifiers.new("Armature", "ARMATURE"); m.object = arm; ob.parent = arm; return arm


# ---- poses: world space, parents first ------------------------------------------------------------------------------------------
class Pose:
    def __init__(self, arm):
        self.arm = arm; self.B = arm.pose.bones
        for b in self.B: b.rotation_mode = "QUATERNION"; b.matrix_basis = Matrix()
        self.up(); self.z = self.B["head"].bone.head_local.z / .905

    def up(self): bpy.context.view_layer.update()

    def turn(self, name, axis, deg):
        b = self.B[name]; h = b.head.copy(); b.matrix = Matrix.Translation(h) @ Matrix.Rotation(np.radians(deg), 4, Vector(axis)) @ Matrix.Translation(-h) @ b.matrix; self.up()

    def nod(self, name, deg): self.turn(name, (1, 0, 0), deg)       # positive lowers what points forward
    def yaw(self, name, deg): self.turn(name, (0, 0, 1), deg)
    def move(self, name, off): b = self.B[name]; b.matrix = Matrix.Translation(Vector(off) * self.z) @ b.matrix; self.up()

    def end(self, name):
        """Where the bone's stretch of limb ends: at the next joint, which need not lie on the bone itself."""
        n, s = name.split(".") if "." in name else (name, ""); k = NEXT.get(n); return (self.B[f"{k}.{s}"].head if k else self.B[name].tail).copy()

    def aim(self, name, to):
        b = self.B[name]; h = b.head.copy(); q = (self.end(name) - h).rotation_difference(Vector(to) - h); b.matrix = Matrix.Translation(h) @ q.to_matrix().to_4x4() @ Matrix.Translation(-h) @ b.matrix; self.up()

    def leg(self, end, s, off=(0, 0, 0), flex=0.0, toe=0.0):
        """Puts a foot at its place at rest plus off (in the ewe's metres). flex swings the cannon bone, toe turns the hoof down."""
        up, lo, ca, ho = (f"{x}.{s}" for x in (("upperarm", "forearm", "hand", "hoof_f") if end == "f" else ("thigh", "shin", "foot", "hoof_h"))); R = self.arm.data.bones; rest = R[ho].head_local; t = rest + Vector(off) * self.z
        k = t + Matrix.Rotation(np.radians(flex), 3, "X") @ (R[ca].head_local - rest); a = self.B[up].head.copy(); L1, L2 = (R[lo].head_local - R[up].head_local).length, (R[ca].head_local - R[lo].head_local).length; d = k - a; r = min(max(d.length, abs(L1 - L2) + 1e-4), (L1 + L2) * .9995); d.normalize()
        pole = Vector((0, 1 if end == "f" else -1, 0)); pole = (pole - d * pole.dot(d)).normalized(); q = (L1 * L1 + r * r - L2 * L2) / (2 * L1 * r); self.aim(up, a + d * (L1 * q) + pole * (L1 * np.sqrt(max(0, 1 - q * q)))); self.aim(lo, k); self.aim(ca, t)
        b = self.B[ho]; b.matrix = Matrix.Translation(b.head.copy()) @ (Matrix.Rotation(np.radians(toe), 3, "X") @ R[ho].matrix_local.to_3x3()).to_4x4(); self.up()


NEXT = dict(upperarm="forearm", forearm="hand", hand="hoof_f", thigh="shin", shin="foot", foot="hoof_h")


def rest(P): pass


def alert(P):
    """Head up, ears forward: it has seen something above."""
    for n, a in (("neck_01", -6), ("neck_02", -4), ("head", 6)): P.nod(n, a)
    P.yaw("neck_02", 9); P.yaw("neck_03", 8); P.yaw("head", 12); [P.yaw("ear." + s, -k * 24) for s, k in (("L", 1), ("R", -1))]; P.leg("f", "L", (0, -.03, 0)); P.leg("h", "R", (0, .05, 0))


def graze(P):
    """Neck stretched down and forward, one foot ahead, until the muzzle is in the grass."""
    P.nod("spine_01", 3); P.nod("spine_02", 4); P.nod("spine_03", 5)
    for a in range(0, 41, 2):                                     # the neck sinks as one piece, then the head hangs from it
        if a > 12: P.nod("spine_01", .9)                          # a lamb's legs are long for its neck, so its chest goes down too
        for n, k in (("neck_01", 28), ("neck_02", 38), ("neck_03", 46)): t = np.radians(k + a); P.aim(n, P.B[n].head + Vector((0, -np.cos(t), -np.sin(t))))
        t = np.radians(74); P.aim("head", P.B["head"].head + Vector((0, -np.cos(t), -np.sin(t))))
        if P.B["head"].tail.z < .05 * P.z: break
    P.nod("jaw", 4); P.leg("f", "L", (0, -.12, 0)); P.leg("f", "R", (0, .06, 0)); P.leg("h", "L", (0, .03, 0)); P.leg("h", "R", (0, -.09, 0)); [P.turn("ear." + s, (0, 1, 0), k * 12) for s, k in (("L", 1), ("R", -1))]


def run(P):
    """At full stretch, when it flees."""
    P.move("pelvis", (0, 0, .10)); [P.nod(n, a) for n, a in (("pelvis", 3), ("spine_01", -3), ("spine_02", -3), ("spine_03", -2), ("neck_01", 16), ("neck_02", 6), ("head", -20))]; [P.yaw("ear." + s, k * 34) for s, k in (("L", 1), ("R", -1))]
    P.leg("f", "L", (0, -.27, .22), 38, -20); P.leg("f", "R", (0, -.17, .20), 8, 25); P.leg("h", "L", (0, .23, .13), 32, 55); P.leg("h", "R", (0, .15, .10), 24, 45); P.nod("tail_01", -35)


def limp(P):
    """Hanging, as it is carried off in a claw: held at the back, all the rest gives way."""
    P.move("pelvis", (0, 0, .55)); [P.nod(n, a) for n, a in (("pelvis", -24), ("spine_01", 14), ("spine_02", 16), ("spine_03", 18), ("neck_01", 26), ("neck_02", 26), ("neck_03", 20), ("head", 14), ("jaw", 9))]; P.yaw("neck_02", 12); P.turn("head", (0, 1, 0), 14)
    for s, k in (("L", 1), ("R", -1)):
        for n, to in (("upperarm", (.02, .10, -1)), ("forearm", (.0, .16, -1)), ("hand", (.0, -.02, -1)), ("hoof_f", (0, .25, -1)), ("thigh", (.05, -.30, -1)), ("shin", (0, .30, -1)), ("foot", (0, .06, -1)), ("hoof_h", (0, .18, -1))): P.aim(f"{n}.{s}", P.B[f"{n}.{s}"].head + Vector((to[0] * k, to[1] + .10 * k * (n in ("forearm", "shin")), to[2])))
        P.turn("ear." + s, (0, 1, 0), k * 52)
    P.nod("tail_01", 18)


POSES = {"Rest": rest, "Alert": alert, "Graze": graze, "Run": run, "Limp": limp}
