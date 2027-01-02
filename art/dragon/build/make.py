"""Builds the dragon, its hatchling and the female from nothing: sculpt, retopology, UVs, texture baking, rig, growth, export, renders.

    blender -b -P make.py -- [output folder] [texture size] [work folder] [norenders] [retopo]

Defaults: the folder above this one, 4096, a temporary folder. Needs rustc on PATH for the geometry kernel.
The low-poly layout is stored in retopo.npz, because the automatic remesher gives a different and often worse mesh each time
the sculpt changes. Add `retopo` to roll new ones after a big change of shape in shape.py.
If a change only fills a gap, `retopo.py -- <work folder> mend` takes the walls of the gap out of the layout that is there."""
import bpy, sys, os, shutil, subprocess, tempfile, time
from concurrent.futures import ThreadPoolExecutor
here = os.path.dirname(os.path.abspath(__file__)); a = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []; renders, reroll = "norenders" not in a, "retopo" in a; a = [x for x in a if x not in ("norenders", "retopo")]
out = os.path.abspath(a[0]) if a else os.path.dirname(here); size = int(a[1]) if len(a) > 1 else 4096; work = os.path.abspath(a[2]) if len(a) > 2 else tempfile.mkdtemp(prefix="dragon_")
tex = os.path.join(work, "tex"); shots = os.path.join(out, "renders"); [os.makedirs(p, exist_ok=True) for p in (work, tex, out, shots)]; t0 = time.time()
dll = os.path.join(work, "geo.dll" if os.name == "nt" else "geo.so"); env = dict(os.environ, DRAGON_GEO_DLL=dll, PYTHONDONTWRITEBYTECODE="1")


def step(script, *args, need=True, form=""):
    r = subprocess.run([bpy.app.binary_path, "-b", "--factory-startup", "-P", os.path.join(here, script), "--", *map(str, args)], env=dict(env, DRAGON_FORM=form) if form else env, cwd=here, capture_output=True, text=True, errors="replace", timeout=900)
    bad = "Traceback" in r.stdout + r.stderr
    if need and (bad or r.returncode): print((r.stdout + r.stderr)[-3000:]); sys.exit(f"{script} failed")
    return not bad


def together(*jobs):
    with ThreadPoolExecutor(len(jobs)) as ex: return [f.result() for f in [ex.submit(step, *j) for j in jobs]]


say = lambda m: print(f"[{time.time() - t0:5.0f}s] {m}", flush=True)
say(f"work folder {work}"); subprocess.run(["rustc", "-O", "-C", "target-cpu=native", "--crate-type", "cdylib", "-o", dll, os.path.join(here, "geo.rs")], check=True); say("kernel built")
if reroll:
    step("retopo.py", work, "prep"); say("sculpt meshed")
    with ThreadPoolExecutor(18) as ex: ok = sum(ex.map(lambda i: step("retopo.py", work, "remesh", i, 31000 + (i % 6) * 1000, need=False), range(1, 19)))
    step("retopo.py", work, "finish"); say(f"retopology picked from {ok} candidates (copy {os.path.join(work, 'low_body.npz')} over retopo.npz to keep it)")
else: shutil.copyfile(os.path.join(here, "retopo.npz"), os.path.join(work, "low_body.npz"))
step("model.py", work); step("ao.py", work, min(size, 2048)); say("unwrapped, occlusion baked")
step("bake.py", work, tex, "body", 512)                              # also lays out the scales the other sets share
together(*[("bake.py", work, tex, s, r) for s, r in (("body", size), ("head", size), ("wing", size), ("hard", size // 2), ("eye", 1024))]); say("textures baked")
pup = os.path.join(work, "baby"); step("fit.py", work, pup, "baby"); step("ao.py", pup, min(size // 2, 2048), form="baby"); say("hatchling fitted")
together(*[("bake.py", work, tex, s, r, pup, "Baby") for s, r in (("body", size // 2), ("head", size // 2), ("wing", size // 2), ("hard", size // 4), ("eye", 1024))]); step("grow.py", "prep", pup, form="baby"); say("hatchling painted")
her = os.path.join(work, "female"); step("fit.py", work, her, "female"); step("ao.py", her, min(size, 2048), form="female"); say("female fitted")
together(*[("bake.py", work, tex, s, r, her, "Female") for s, r in (("body", size), ("head", size), ("wing", size), ("hard", size // 2), ("eye", 1024))]); step("grow.py", "prep", her, form="female"); say("female painted")
step("export.py", work, tex, out); step("grow.py", "blend", pup, her, out, tex); step("grow.py", "glb", pup, her, out); say("exported")
plain = os.path.join(out, "textures"); half = size // 2                 # what the game needs to colour each dragon by its own traits
together(*[("coat.py", work, plain, s, r) for s, r in (("body", half), ("head", half), ("wing", half), ("hard", half // 2), ("eye", 512))])
together(*[("coat.py", work, plain, s, r, pup, "Baby") for s, r in (("body", half), ("head", half // 2), ("wing", half // 2), ("hard", half // 4), ("eye", 512))]); step("looks.py", out); say("shapes and patterns made")
if renders:
    for pair in (("perch", "portrait"), ("calm", "glide")): together(*[("beauty.py", work, tex, shots, s, 100, 256) for s in pair])
    b, parts = os.path.join(out, "Dragon.blend"), os.path.join(work, "shots"); os.makedirs(parts, exist_ok=True); together(("growth.py", b, shots, "hatchling", 100, 256), ("growth.py", b, shots, "family", 100, 256))
    together(*[("growth.py", b, parts, s, 100, 192) for s in ("stage0", "stage1", "stage2")]); together(*[("growth.py", b, parts, s, 100, 192) for s in ("stage3", "lineup")]); together(*[("growth.py", b, parts, "film", 100, 48, i, min(i + 69, 210)) for i in (1, 71, 141)])
    step("growth.py", b, parts, "sheet"); step("growth.py", b, parts, "cut"); [shutil.copyfile(os.path.join(parts, f), os.path.join(shots, f)) for f in ("dragon_growth.png", "dragon_growth.mp4")]
    for pair in (("female", "female_glide"), ("female_portrait", "pair")): together(*[("growth.py", b, shots, s, 100, 256) for s in pair])
    together(*[("growth.py", b, parts, s, 100, 192) for s in ("her_stage0", "her_stage1", "her_stage2")]); together(*[("growth.py", b, parts, s, 100, 192) for s in ("her_stage3", "her_lineup")])
    step("growth.py", b, parts, "her_sheet"); shutil.copyfile(os.path.join(parts, "dragon_female_growth.png"), os.path.join(shots, "dragon_female_growth.png")); say("rendered")
