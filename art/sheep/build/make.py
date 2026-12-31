"""Builds the ewe, the ram and the lamb from nothing: sculpt, low-poly mesh, UVs, textures, rig, poses, export, renders.

    blender -b -P make.py -- [output folder] [texture size] [work folder] [norenders] [retopo]

Defaults: the folder above this one, 2048, a temporary folder. Needs rustc on PATH, and the dragon's scripts in art/dragon/build,
which bring the geometry kernel and the sculpting tools. The renders also need art/dragon/Dragon.blend.
The low-poly layout is stored in retopo.npz, so that every build gives the same mesh. Add `retopo` to roll new ones after a big
change of shape in shape.py."""
import bpy, os, shutil, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor
here = os.path.dirname(os.path.abspath(__file__)); dragon = os.path.join(here, "..", "..", "dragon"); a = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []; renders, reroll = "norenders" not in a, "retopo" in a; a = [x for x in a if x not in ("norenders", "retopo")]
out = os.path.abspath(a[0]) if a else os.path.dirname(here); size = int(a[1]) if len(a) > 1 else 2048; work = os.path.abspath(a[2]) if len(a) > 2 else tempfile.mkdtemp(prefix="sheep_"); tex = os.path.join(work, "tex"); shots = os.path.join(out, "renders"); [os.makedirs(p, exist_ok=True) for p in (work, tex, out, shots)]; t0 = time.time()
dll = os.path.join(work, "geo.dll" if os.name == "nt" else "geo.so"); env = dict(os.environ, DRAGON_GEO_DLL=dll, PYTHONDONTWRITEBYTECODE="1"); say = lambda m: print(f"[{time.time() - t0:5.0f}s] {m}", flush=True)


def step(script, *args, need=True):
    r = subprocess.run([bpy.app.binary_path, "-b", "--factory-startup", "-P", os.path.join(here, script), "--", *map(str, args)], env=env, cwd=here, capture_output=True, text=True, errors="replace", timeout=900); bad = "Traceback" in r.stdout + r.stderr or r.returncode
    if need and bad: print((r.stdout + r.stderr)[-3000:]); sys.exit(f"{script} failed")
    return not bad


def together(jobs, width=3, **k):                                        # more at once would fill the graphics memory
    with ThreadPoolExecutor(width) as ex: return [f.result() for f in [ex.submit(step, *j, **k) for j in jobs]]


say(f"work folder {work}"); subprocess.run(["rustc", "-O", "-C", "target-cpu=native", "--crate-type", "cdylib", "-o", dll, os.path.join(dragon, "build", "geo.rs")], check=True); say("kernel built")
if reroll: n = sum(together([("model.py", work, "remesh", i + 1, (6400, 6800, 7200, 7600)[i % 4]) for i in range(12)], 6, need=False)); step("model.py", work, "pick"); say(f"layout picked from {n} (copy {os.path.join(work, 'low.npz')} over retopo.npz to keep it)")
else: shutil.copyfile(os.path.join(here, "retopo.npz"), os.path.join(work, "low.npz"))
step("model.py", work, "build"); say("ewe, ram and lamb fitted and unwrapped"); together([("bake.py", work, tex, f, size) for f in ("Ewe", "Ram", "Lamb")]); say("textures baked"); step("export.py", work, tex, out); say("exported")
if renders: together([("beauty.py", os.path.join(out, "Sheep.blend"), os.path.join(dragon, "Dragon.blend"), shots, s, 100, 256) for s in ("flock", "ram", "dragon")]); say("rendered")
