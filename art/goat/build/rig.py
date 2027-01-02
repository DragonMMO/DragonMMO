"""Skeleton, skin weights and poses. The bones are the sheep's: same names, parents and meaning, so that the game moves a goat as it moves a sheep."""
from common import *  # noqa: F403
import bpy, shape
from mathutils import Matrix, Vector
R = sheep("rig"); bones, along, reach, Pose = R.bones, R.along, R.reach, R.Pose


def armature(sh, name="Goat_Rig"):
    """Joints sit where this form has them. Every bone keeps the direction it has on the doe, because shapes only blend between equal rotations at rest."""
    T, E = bones(sh), bones(shape.Goat("Doe", fine=False)); ad = bpy.data.armatures.new(name); ob = bpy.data.objects.new(name, ad); bpy.context.scene.collection.objects.link(ob); bpy.context.view_layer.objects.active = ob; bpy.ops.object.mode_set(mode="EDIT")
    for n, (h, t, p, _) in T.items():
        b = ad.edit_bones.new(n); b.head, b.tail = Vector(h), Vector(h + unit(E[n][1] - E[n][0]) * np.linalg.norm(t - h)); b.align_roll(Vector(E[n][3])); b.use_deform = n != "root"
        if p: b.parent = ad.edit_bones[p]
    bpy.ops.object.mode_set(mode="OBJECT"); ob.show_in_front = True; return ob, T


def weights(sh, d, names):
    """Left half. Worked out on the doe, and the same on every form."""
    T = bones(sh); v = d["Doe"].astype(float); nb = int(d["nbody"]); p = v[:nb]; ix = {n: i for i, n in enumerate(names)}; W = np.zeros((len(v), len(names)))
    def put(cols, w, k):
        for c, n in enumerate(cols): W[:nb, ix[n if n in ix else n + ".L"]] += w[:, c] * k
    # trunk, neck and head as one chain
    chain = ["pelvis", "spine_01", "spine_02", "spine_03", "neck_01", "neck_02", "neck_03"]; J = [T[n][0] for n in chain] + [T["neck_03"][1], T["head"][1]]; tr = along(p, J, [.07, .07, .07, .07, .06, .05, .035]); h = sh.head_inv(p)
    hd = ss(-.08, .16, h[:, 1] - .35 * np.maximum(-h[:, 2] - .15, 0)) * ss(-.62, -.42, h[:, 2]); tr[:, :7] *= (1 - hd)[:, None]; tr[:, 7] = tr[:, 7] * (1 - hd) + hd; far = np.where((h[:, 1] < -.05) | (h[:, 2] < -.6), 0, 1); tr[:, 6] += tr[:, 7] * (1 - far) * (1 - hd); tr[:, 7] *= 1 - (1 - far) * (1 - hd)
    tr /= tr.sum(1, keepdims=True); f, q = sh.FORE, sh.HIND
    # legs: how much a point belongs to one falls off into the trunk
    fj = [f["shoulder"], f["elbow"], f["knee"], f["fetlock"], T["hoof_f.L"][1]]; hj = [q["hip"], q["stifle"], q["hock"], q["fetlock"], T["hoof_h.L"][1]]
    def limb(J, r): return np.stack([reach(p, a, b) / x for a, b, x in zip(J[:-1], J[1:], r)], 1).min(1)
    A, B = limb(fj, (.085, .070, .05, .05)), limb(hj, (.125, .100, .06, .06)); wide = np.interp(p[:, 2], [.36, .44, .56, .68], [1, .95, .55, .0]); widh = np.interp(p[:, 2], [.34, .44, .60, .735], [1, .97, .62, .0]); x = ss(-.005, .030, p[:, 0])
    ga = np.where(p[:, 1] < .04, 1, 0) * np.where(p[:, 2] < .34, 1.0, ss(1.55, .75, A) * wide * x); gb = np.where(p[:, 1] >= .04, 1, 0) * np.where(p[:, 2] < .33, 1.0, ss(1.50, .70, B) * widh * x); tl = ss(.0, .022, (p - T["tail_01"][0]) @ unit(T["tail_01"][1] - T["tail_01"][0]) - .006) * ss(.055, .034, reach(p, *T["tail_01"][:2]).clip(0) * 0 + np.minimum(reach(p, *T["tail_01"][:2]), reach(p, *T["tail_02"][:2])))
    gb *= 1 - tl; body = np.clip(1 - ga - gb - tl, 0, 1)
    put(chain + ["head"], tr, body); put(["upperarm", "forearm", "hand", "hoof_f"], along(p, fj, [.040, .026, .014]), ga); put(["thigh", "shin", "foot", "hoof_h"], along(p, hj, [.055, .030, .014]), gb); put(["tail_01", "tail_02"], along(p, [T["tail_01"][0], T["tail_02"][0], T["tail_02"][1]], [.02]), tl)
    cl = ss(.14, .04, reach(p, *T["clavicle.L"][:2])) * .45 * x; mv = W[:nb, ix["spine_03"]] * cl; W[:nb, ix["spine_03"]] -= mv; W[:nb, ix["clavicle.L"]] += mv      # the shoulder blade slides under the skin
    jaw = ss(.0, -.045, h[:, 2] - np.interp(h[:, 1], [.0, .25, .63, .80, .90, 1.0], [-.18, -.11, -.112, -.142, -.158, -.160])) * ss(.08, .34, h[:, 1]) * (h[:, 2] > -.45); mv = W[:nb, ix["head"]] * jaw; W[:nb, ix["head"]] -= mv; W[:nb, ix["jaw"]] += mv
    W[:nb] /= np.maximum(W[:nb].sum(1, keepdims=True), 1e-9); e = edges(d["f"][d["part"] == 0]); W[:nb] = np.where((h[:, 1] > .5)[:, None] & (h[:, 2] > -.5)[:, None], spread(W[:nb], e, 1), spread(W[:nb], e, 5))
    on = {"ear": "ear.L", "horn": "head", "claw_f": "hoof_f.L", "claw_h": "hoof_h.L", "dew_f": "hand.L", "dew_h": "foot.L"}       # ears, hooves and horns ride on one bone, and long hair on the skin that it grows from
    for i, k in enumerate(d["key"]):
        m = np.flatnonzero(d["vpart"] == i)
        if not i: continue
        if d["name"][i] != "hair": W[m, ix[on.get(str(k)) or on[str(k)[:str(k).rindex("_")]]]] = 1; continue
        r = d["root"][m - nb]; near = np.array([np.argsort(np.linalg.norm(p - a, axis=1))[:4] for a in r]); g = 1 / np.maximum(np.linalg.norm(p[near] - r[:, None], axis=2), 1e-3); W[m] = (W[near] * (g / g.sum(1, keepdims=True))[..., None]).sum(1)
        if k == "throat": q = W[m][:, ix["upperarm.L"]] * .85 * d["deep"][m - nb]; W[m, ix["upperarm.L"]] -= q; W[m, ix["spine_03"]] += q      # between the legs the tips stay with the chest when a leg swings
    m = d["vpart"] == 1; t = (v[m] - T["ear.L"][0]) @ unit(T["ear.L"][1] - T["ear.L"][0]); k = ss(-.005, .025, t); W[m] = 0; W[m, ix["ear.L"]] = k; W[m, ix["head"]] = 1 - k
    m = np.flatnonzero((d["vpart"] == list(d["key"]).index("beard")) & (np.r_[np.zeros(nb), d["deep"]] > .1)); j, k = ix["jaw"], ix["head"]; over = np.maximum(W[m, j] - .48, 0); W[m, j] -= over; W[m, k] += over      # the game finds the mouth by what hangs on the jaw most, and that may not be the beard
    m = np.abs(v[:, 0]) < 1e-9; W[m] = (W[m] + W[m][:, other(names)]) / 2; o = np.argsort(-W, 1)[:, 4:]; np.put_along_axis(W, o, 0, 1); W[W < .012] = 0; return W / W.sum(1, keepdims=True)


def other(names): return np.array([names.index(n[:-2] + (".R" if n.endswith(".L") else ".L")) if n[-2:] in (".L", ".R") else i for i, n in enumerate(names)])


def bind(ob, info, sh, W, names):
    """Mirrors the weights to the right half and hangs the mesh on a new skeleton."""
    arm, T = armature(sh); w = W[info["src"]]; r = info["side"] < 0; w[r] = w[r][:, other(names)]
    for j in np.flatnonzero(w.max(0) > 0):
        g = ob.vertex_groups.new(name=names[j]); i = np.flatnonzero(w[:, j] > 0); q = np.round(w[i, j], 3)
        for x in np.unique(q): g.add(i[q == x].tolist(), float(x), "REPLACE")
    m = ob.modifiers.new("Armature", "ARMATURE"); m.object = arm; ob.parent = arm; return arm


# ---- poses: most are the sheep's ------------------------------------------------------------------------------------------------
def graze(P):
    """Neck stretched down and forward, one foot ahead, until the muzzle is in the grass. The legs are long, so the chest goes down too."""
    P.nod("spine_01", 3); P.nod("spine_02", 4); P.nod("spine_03", 5)
    for a in range(0, 56, 2):
        if a > 14: P.nod("spine_01", .7)
        for n, k in (("neck_01", 26), ("neck_02", 36), ("neck_03", 44)): t = np.radians(k + a); P.aim(n, P.B[n].head + Vector((0, -np.cos(t), -np.sin(t))))
        t = np.radians(72); P.aim("head", P.B["head"].head + Vector((0, -np.cos(t), -np.sin(t))))
        if P.B["head"].tail.z < .05 * P.z: break
    P.nod("jaw", 4); P.leg("f", "L", (.035, -.14 if P.z > .8 else -.04, 0)); P.leg("f", "R", (-.015, .07, 0)); P.leg("h", "L", (0, .03, 0)); P.leg("h", "R", (0, -.09, 0)); [P.turn("ear." + s, (0, 1, 0), k * 12) for s, k in (("L", 1), ("R", -1))]


def limp(P):
    """As the sheep's, but a long neck that hangs by its own weight is not rolled up."""
    R.limp(P); [P.nod(n, a) for n, a in (("neck_01", -4), ("neck_02", -6), ("neck_03", -6), ("head", -10))]


POSES = {"Rest": R.rest, "Alert": R.alert, "Graze": graze, "Run": R.run, "Limp": limp}
