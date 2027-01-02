"""Checks the finished .glb files, and measures what the game wants to know. check.py -- folder      (export.py does it too)"""
import json, os, struct, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *  # noqa: F403
# name and parent of every bone of the sheep's. The game moves a goat with the same code, so these may not differ
SIDE = ["clavicle<spine_03", "upperarm<clavicle", "forearm<upperarm", "hand<forearm", "hoof_f<hand", "thigh<pelvis", "shin<thigh", "foot<shin", "hoof_h<foot"]
BONES = {"pelvis": "root", "spine_01": "pelvis", "spine_02": "spine_01", "spine_03": "spine_02", "neck_01": "spine_03", "neck_02": "neck_01", "neck_03": "neck_02", "head": "neck_03", "jaw": "head", "tail_01": "pelvis", "tail_02": "tail_01",
         **{f"ear.{s}": "head" for s in "LR"}, **{a + "." + s: b + ("" if b in ("spine_03", "pelvis") else "." + s) for s in "LR" for a, b in (q.split("<") for q in SIDE)}}
LONG = dict(Doe=(1.20, .78), Buck=(1.45, .95), Kid=(.62, .48))              # from nose to tail, and height at the shoulder


def read(path):
    """What the game's converter takes from a .glb: one mesh, its skin and the joints at rest. y is up, and it looks along +z."""
    b = open(path, "rb").read(); n = struct.unpack_from("<I", b, 12)[0]; j = json.loads(b[20:20 + n]); raw = b[28 + n:]
    def acc(i):
        a = j["accessors"][i]; w = j["bufferViews"][a["bufferView"]]; k = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}[a["type"]]; t = {5121: np.uint8, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}[a["componentType"]]; assert "byteStride" not in w
        return np.frombuffer(raw, t, a["count"] * k, w.get("byteOffset", 0) + a.get("byteOffset", 0)).reshape(a["count"], k)
    assert len(j["meshes"]) == len(j["skins"]) == len(j["materials"]) == 1; (p,) = j["meshes"][0]["primitives"]; A = p["attributes"]; joints = j["skins"][0]["joints"]; q = [j["nodes"][i] for i in joints]; assert not any(k.startswith("JOINTS_") and k != "JOINTS_0" for k in A), "more than 4 bones"
    up = {c: i for i, x in enumerate(j["nodes"]) for c in x.get("children", ())}; rest = np.linalg.inv(acc(j["skins"][0]["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1))
    return dict(at=acc(A["POSITION"]), normal=acc(A["NORMAL"]), uv=acc(A["TEXCOORD_0"]), joints=acc(A["JOINTS_0"]), weights=acc(A["WEIGHTS_0"]), index=acc(p["indices"]), names=[x["name"] for x in q], parents=[j["nodes"][up[i]]["name"] if i in up else None for i in joints], turn=np.array([x.get("rotation", (0, 0, 0, 1)) for x in q]), images=len(j["images"]), rest=rest)


def measure(g):
    """Metres: nose to tail, height at the shoulder, middle of the trunk above the hooves and from there to its skin, where the mouth is, and how low it gets when the neck hangs from its root."""
    at, nm = g["at"], g["names"]; joint = lambda n: g["rest"][nm.index(n)][:3, 3]; first = np.array(nm)[g["joints"][np.arange(len(at)), g["weights"].argmax(1)]]; of = lambda *k: np.isin(first, [n for n in nm if n.startswith(k)]); body = of("pelvis", "spine", "clavicle", "thigh", "upperarm")
    bare = ~of("ear") & ((first != "head") | (at[:, 1] < joint("ear.L")[1])); long = np.ptp(at[bare, 2]); s = joint("upperarm.L")[2]; near = of("spine", "clavicle") & (abs(at[:, 2] - joint("clavicle.L")[2]) < .05 * long); withers = at[near, 1].max(); mid = (joint("spine_02")[2] + joint("spine_01")[2]) / 2; ring = at[body & (abs(at[:, 2] - mid) < .04 * long)]
    lo, hi = ring[:, 1].min(), ring[:, 1].max(); w = (g["weights"] / g["weights"].sum(1, keepdims=True)).max(1); jaw = at[(first == "jaw") & (w > .5)]; mouth = jaw[(jaw[:, 2] - jaw[:, 1]).argmax()]; root = joint("neck_01"); reach = np.linalg.norm(joint("head") - root) + np.linalg.norm(mouth - joint("head")); return dict(long=long, withers=withers, trunk=(lo + hi) / 2, skin=(hi - lo) / 2, wide=np.ptp(ring[:, 0]) / 2, mouth=mouth, neck=root[1], reach=root[1] - reach)


def herd(out, log=print, sheep_glb=os.path.join(HERE, "..", "..", "sheep", "Sheep.glb")):
    G = {f: read(os.path.join(out, file(f) + ".glb")) for f in FORMS}; a = G["Doe"]
    assert dict(zip(a["names"], a["parents"])) == BONES or {k: v for k, v in zip(a["names"], a["parents"]) if v != "root" and v is not None and "Rig" not in v} == {k: v for k, v in BONES.items() if k != "pelvis"}, "other bones than the sheep's"
    if os.path.exists(sheep_glb): s = read(sheep_glb); assert s["names"] == a["names"] and s["parents"] == [p.replace("Goat", "Sheep") if p else p for p in a["parents"]], "other bones than in Sheep.glb"; log(f"the {len(a['names'])} bones and their parents are those of Sheep.glb, in the same order")
    for f, g in G.items():                                                   # shapes can only blend when all of this is the same
        for k in ("uv", "joints", "weights", "index"): assert np.array_equal(a[k], g[k]), f"{f}: other {k}"
        assert a["names"] == g["names"], f"{f}: other bones"; t = 2 * np.arccos(np.clip(np.abs((a["turn"] * g["turn"]).sum(1)), 0, 1)).max(); L = np.linalg.norm(g["normal"], axis=1); assert t < .01, f"{f}: a bone is turned by {t}"; assert np.isfinite(g["at"]).all() and abs(L - 1).max() < 1e-3, f"{f}: bad normals"
        w = g["weights"].astype(float); w = w / (255 if g["weights"].dtype == np.uint8 else 1); assert np.allclose(w.sum(1), 1, atol=1e-3), f"{f}: weights"; q = g["at"]; m = measure(g); n = len(g["index"]) // 3; assert abs(q[:, 1].min()) < .002 * SIZE[f], f"{f}: hooves at {q[:, 1].min()}"; assert n < 20000, f"{n} triangles"
        for k, want in zip(("long", "withers"), LONG[f]): assert abs(m[k] / want - 1) < .04, f"{f}: {k} is {m[k]:.3f} instead of {want}"
        log(f"{file(f)}.glb: {len(q)} vertices, {n} triangles, up to {(w > 0).sum(1).max()} bones each, {g['images']} images, {os.path.getsize(os.path.join(out, file(f) + '.glb')) / 1e6:.1f} MB, bones turned by at most {t:.1e}"); log(f"    nose to tail {m['long']:.3f}, shoulder {m['withers']:.3f}, all of it {np.ptp(q[:, 0]):.2f} wide, {np.ptp(q[:, 1]):.2f} high, {np.ptp(q[:, 2]):.2f} long, hooves at {q[:, 1].min():.4f}")
        log(f"    middle of the trunk at {m['trunk']:.3f}, {m['skin']:.3f} from there to its skin ({m['wide']:.3f} to the side), mouth at {m['mouth'].round(3).tolist()}, root of the neck at {m['neck']:.3f}, neck and head straight down put the mouth at {m['reach']:.3f}")
    return G


if __name__ == "__main__": herd(argv[0])
