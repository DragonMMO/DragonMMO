# Sheep

Food for dragons: a ewe, a ram with curled horns, and a lamb. Each is one mesh with one material, 16,092 triangles, 32 bones and at most 4 bones per vertex. They have their real size: the ewe is 1.3 m long and 0.98 m high, the ram slightly larger, the lamb 0.61 m long and 0.55 m high. Beside the dragon's *model*, which the game draws 1.7 times larger, make them 1.7 times smaller.

`cargo run --release -p tools -- creature sheep` turns them into the files that the game loads, with three simpler shapes for a distance. Walking, grazing and running are code, in [the rig](../../crates/rig/src/hoofed.rs). The poses in `Sheep.blend` were only a guide for it.

Only the scripts in `build/` and `model.json` are in Git. `cargo run --release -p tools -- fetch sheep` gets the other files, and the command at the end makes them again. [Large assets](../../CONTRIBUTING.md#large-assets) says how to publish new ones.

| File | Use |
| --- | --- |
| `Sheep.blend` | Master file with all three. Poses are stored as actions for each form, such as `Ewe_Graze`: `Rest`, `Alert`, `Graze`, `Run`, `Limp`. *Limp* is a sheep that hangs in a claw. |
| `Sheep.glb`, `SheepRam.glb`, `SheepLamb.glb` | Ewe, ram and lamb at rest, with half-size textures built in. |
| `textures/` | `T_Sheep_*` for the ewe, `T_SheepRam_*`, `T_SheepLamb_*`: `BaseColor` (sRGB), `Normal`, `ORM` (red = occlusion, green = roughness, blue = metallic). |
| `model.json` | How these files become the model in the game. |
| `renders/` | Showcase images. |
| `build/` | Scripts that generate all of the above. |

## Notes

- The three match vertex for vertex: same order, triangles, UVs, weights, bones and rest rotations. So shapes in between, such as a half-grown sheep, are a blend. The export stops if this isn't true any more.
- The ewe and the lamb have horns too, shrunk to at most 2 mm and hidden in the skull.
- Normal maps are OpenGL style (green up). Left and right share the same texture space.
- `build/` uses the sculpting tools in `art/dragon/build`. A change there can change the sheep.
- Rebuilding overwrites the files here, including hand edits to `Sheep.blend`. Save edited versions under another name.

Rebuild (needs Blender 5.2 and Rust). `build/retopo.npz` holds the chosen low-poly layout, so the result is the same every time:

```
blender -b -P build/make.py
```
