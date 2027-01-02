# Dragon

Four-legged winged dragon that grows from hatchling (5 kg, 1.4 m long, 2.5 m wingspan) to adult (1000 kg, 11.8 m long, 14.8 m wingspan). 95,484 triangles, 120 bones, at most 4 bones per vertex, the same at every age and for both sexes. The female is slimmer and 12.3 m long, with a longer neck and tail, a narrower head, shorter horns, a low crest instead of spines, and a brighter green skin with rings. These are the sizes of the model. In the game an adult is 1.7 times as long and a hatchling weighs 625 kg (`SCALE` and `HATCHLING` in `crates/flight/src/anatomy.rs`).

Only the scripts in `build/` and one picture are in Git. `cargo run --release -p tools -- fetch dragon` gets the other files, 566 MB. [Large assets](../../CONTRIBUTING.md#large-assets) says how to publish new ones.

| File | Use |
| --- | --- |
| `Dragon.blend` | Master file. Select the rig: *Growth* under *Object Properties > Custom Properties* runs from 0 (hatchling) to 1 (adult), *Female* from 0 (male) to 1 (female), *Real Size* at 0 draws every age as large as the adult. Poses are stored as actions: `Pose_Rest`, `Pose_Alert`, `Pose_Calm`, `Pose_Glide`, `Pose_Sit`, `Pose_Play`. |
| `Dragon.fbx` | Adult male for engine import, bind pose, uses `textures/`. |
| `Dragon.glb` | Adult male as a single file with half-size textures built in. |
| `DragonFemale.glb` | Adult female, with half-size textures built in. |
| `DragonBaby.glb` | Hatchling at true size, textures built in. It grows into either sex. |
| `DragonGrowth.glb` | Adult male with a `Baby` morph target and a 4-second `Growth` clip. It keeps the adult textures, because this format cannot blend textures. |
| `DragonLooks.bin` | Named shapes and pieces, such as a longer neck or a second pair of horns, for the [looks](../../docs/11-looks.md) of the game. Only `tools dragon` reads it. |
| `textures/` | `T_Dragon_*` for the adult male, `T_DragonFemale_*` for the adult female, `T_DragonBaby_*` for the hatchling: `BaseColor` (sRGB), `Normal`, `ORM` (red = occlusion, green = roughness, blue = metallic), wing `Transmission`. `Detail`, `Where`, `Fields` and `Cells` have no colours, but say what is where, so that the game can colour each dragon by its own traits. It no longer uses `BaseColor`. |
| `renders/` | Showcase images. |
| `build/` | Scripts that generate all of the above. |

## Growth

`DragonBaby.glb` and `DragonFemale.glb` match `Dragon.glb` vertex for vertex: same order, triangles, UVs, weights, bone names, parents and rest rotations. With `g` from 0 to 1:

- mass = 5 × 200^g kg, size = cube root of (mass / 1000), so g = ln(mass / 5) / ln 200
- divide the hatchling's positions by its size, 0.171, to bring it to the adult's scale
- blend vertex positions, normals, joint rest positions and textures from hatchling to adult by `g`, then scale everything by size

At the adult's scale, the hips, spine, legs and wings keep the same joints at every age. Only the neck, tail, head and toes change.

The game does this itself: `tools dragon` packs both models into one file, with four simpler levels of 40,000 to 2,200 triangles for dragons farther away. Its weights run from 625 to 4913 kg instead, and `young` in `crates/flight/src/anatomy.rs` bends `g` so that its juvenile and subadult look like the ones here.

To grow a female, use `DragonFemale.glb` and its textures as the adult in the same steps. She keeps the male's hip, spine, leg and wing joints, so his animations work on her. In the game she is one [trait](../../docs/11-looks.md) of a look among many, so there are also dragons between the two.

An engine that cannot move rest joints can use `DragonGrowth.glb` instead. In a bent neck or tail the skin is then up to 6 mm off at hatchling size.

Eyes: the pupil is 0.036 of the texture wide (half width) on both adults and 0.090 on the hatchling. A plain blend gives a soft-edged pupil in between; `Dragon.blend` shows how to keep it sharp.

## Notes

- Normal maps are OpenGL style (green up). For Unreal, turn on *Flip Green Channel*.
- FBX cannot carry the `ORM` or `Transmission` maps: connect them in the engine material.
- Left and right share the same texture space, so unique markings on one side need a second UV set.
- Fold a wing so that all fingers hang below the forearm and the leading one is the lowest. In any other order the skin turns inside out and cuts through itself. When it is folded flat, its upper and lower side still touch in places, which only shows without back-face culling. `crates/rig/src/wings.rs` has the angles that the game uses.
- `wing_shoulder` carries the skin between the flank and the upper arm. Turn it half as far as `wing_upper`, around the joint of that one, or the skin there is wrung when a wing folds: the arm turns by some 80 degrees around its own length. The poses in `Dragon.blend` and the game do that.
- Rebuilding overwrites the files here, including hand edits to `Dragon.blend`. Save edited versions under another name.

Rebuild (needs Blender 5.2 and Rust). `build/retopo.npz` holds the chosen low-poly layout, so the result is the same every time:

```
blender -b -P build/make.py
```
