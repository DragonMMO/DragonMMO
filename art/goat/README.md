# Goat

A wild goat of the cliffs, as food for dragons: a doe with slender horns, a buck with long ridged ones and a beard, and a kid. Each is one mesh with one material, 16,892 triangles, 32 bones and at most 4 bones per vertex. They have their real size:

| | Nose to tail | Shoulder | Height with horns |
| --- | --- | --- | --- |
| Doe | 1.19 m | 0.80 m | 1.13 m |
| Buck | 1.43 m | 0.97 m | 1.50 m |
| Kid | 0.62 m | 0.49 m | 0.60 m, without horns |

Beside the dragon's *model*, which the game draws 1.7 times larger, make them 1.7 times smaller.

The bones have the names, parents and meaning of [the sheep's](../sheep/README.md), so the same code can move both. The poses in `Goat.blend` are only a guide for it.

| File | Use |
| --- | --- |
| `Goat.blend` | Master file with all three. Poses are stored as actions for each form, such as `Doe_Graze`: `Rest`, `Alert`, `Graze`, `Run`, `Limp`. *Limp* is a goat that hangs in a claw. |
| `Goat.glb`, `GoatBuck.glb`, `GoatKid.glb` | Doe, buck and kid at rest, with half-size textures built in. |
| `textures/` | `T_Goat_*` for the doe, `T_GoatBuck_*`, `T_GoatKid_*`: `BaseColor` (sRGB), `Normal`, `ORM` (red = occlusion, green = roughness, blue = metallic). |
| `renders/` | Showcase images. |
| `build/` | Scripts that generate all of the above. |

## Notes

- The three match vertex for vertex: same order, triangles, UVs, weights, bones and rest rotations. So shapes in between, such as a half-grown goat, are a blend. The export stops if this isn't true any more, or if the bones are not the sheep's. `check.py` says what it checks and measures.
- The coat is short, so muscles and joints are modelled, and the hair itself is only in the textures. The long hair under the neck, along the back, behind the thighs, at the tail and at the chin is made of sheets with a ragged edge. The kid has them only at the tail. Its others wait inside the body.
- The beard hangs on the head more than on the jaw. The game finds the mouth by what follows the jaw most, and that has to be the lips.
- Normal maps are OpenGL style (green up). Left and right share the same texture space.
- `build/` uses tools of `art/sheep/build` and `art/dragon/build`. A change there can change the goat.
- Rebuilding overwrites the files here, including hand edits to `Goat.blend`. Save edited versions under another name.

Rebuild (needs Blender 5.2 and Rust). `build/retopo.npz` holds the chosen low-poly layout, so the result is the same every time:

```
blender -b -P build/make.py
```
