# Deer

A hookhorn deer, named after its antlers, which curve down and forward. It is 1.6 m long in the game, a quarter longer than a ewe. It has one material, 39 bones, at most 4 bones per vertex, and four levels: 18,750, 4,687, 1,172 and 291 triangles. There is one adult with antlers for all of them, and no doe or fawn yet.

`cargo run --release -p tools -- creature deer` turns it into the files that the game loads. On the way there it

- gives the bones the names that the sheep have, because in the files they only have numbers. Which is which is in [model.json](model.json),
- moves the legs into an even stance, because it was modelled with one foot ahead of the other,
- gives it its size, with the origin on the ground between its feet,
- takes the three pictures out of the full model. They are the same in all four.

Deer live like sheep: [the simulation](../../crates/sim/src/herd.rs) and [the rig](../../crates/rig/src/hoofed.rs) are the same for both. The files hold no animations. How large and heavy a deer is, is in [deer.jsonld](../../ontology/data/creatures/deer.jsonld), and after a change of its size this command has to run again. Where the herds live is in [regions.jsonld](../../ontology/data/regions.jsonld).

Only this text and `model.json` are in Git. `cargo run --release -p tools -- fetch deer` gets the files. [Large assets](../../CONTRIBUTING.md#large-assets) says how to publish new ones.

| File | Use |
| --- | --- |
| `hookhorn_deer_lod0.glb` to `_lod3.glb` | The four levels, each with its pictures: `BaseColor`, `Normal` (green up) and roughness in green |
| `hookhorn_deer_source.blend` | All four with their skeleton, for Blender 4.3 or newer |

## Where it comes from

A contributor made it for this project with AI tools: they worked out the idea with ChatGPT, Meshy (with a paid plan) made mesh, textures and skeleton, and ChatGPT helped to make the simpler levels in Blender.

- **Our other models come from scripts** that Opus 5.6 writes, see [Style](../../docs/8-style.md#models). This one doesn't, so nobody can make it again from this folder. Changes go into the `.blend` file.
- **The contributor agreed**, before it was published, that it is given away under the [MIT licence](../../LICENSE).

## Notes

- The nose points along +Z and up is +Y in the `.glb` files.
- `model.json` says which number is which bone. A new export has to keep the numbers.
- `cargo run --release -p tools --example herd -- sheet.png deer male run` takes pictures of it beside a ewe, also for `graze`, `walk`, `trot`, `watch`, `hang`, `eaten` and `lie`.
