# Deer

A hookhorn deer, named after its antlers, which curve down and forward. It is 1.6 m long in the game, a quarter longer than a ewe. It has one material, 39 bones, at most 4 bones per vertex, and four levels: 18,750, 4,687, 1,172 and 291 triangles. There is one adult with antlers for all of them, and no doe or fawn yet.

`cargo run --release -p tools -- deer` turns it into the files that the game loads. On the way there it

- gives the bones the names that the sheep have, because in the files they only have numbers,
- moves the legs into an even stance, because it was modelled with one foot ahead of the other,
- gives it its size, with the origin on the ground between its feet,
- takes the three pictures out of the full model. They are the same in all four.

Deer live like sheep: [the simulation](../../crates/sim/src/sheep.rs) and [the rig](../../crates/rig/src/sheep.rs) are the same for both. The files hold no animations. Where the herds live and how many deer each has is in [sheep.ron](../../assets/data/sheep.ron), and what one weighs in [hunt.ron](../../assets/data/hunt.ron). The size is `DEER` in [the protocol](../../crates/protocol/src/sheep.rs), and after a change to it this command has to run again.

Only this text is in Git. `cargo run --release -p tools -- fetch deer` gets the files. [Large assets](../../CONTRIBUTING.md#large-assets) says how to publish new ones.

| File | Use |
| --- | --- |
| `hookhorn_deer_lod0.glb` to `_lod3.glb` | The four levels, each with its pictures: `BaseColor`, `Normal` (green up) and roughness in green |
| `hookhorn_deer_source.blend` | All four with their skeleton, for Blender 4.3 or newer |

## Where it comes from

A contributor made it for this project with AI tools: they worked out the idea with ChatGPT, Meshy (with a paid plan) made mesh, textures and skeleton, and ChatGPT helped to make the simpler levels in Blender.

- **Our other models come from scripts** that Opus 5.6 writes, see [Style](../../docs/8-style.md#models). This one doesn't, so nobody can make it again from this folder. Changes go into the `.blend` file.
- **Before it is published**, the contributor has to confirm that they have the rights to give it away under the [MIT licence](../../LICENSE). Their notes leave that open.

## Notes

- The nose points along +Z and up is +Y in the `.glb` files.
- `NAMES` in [the command](../../crates/tools/src/deer.rs) says which number is which bone. A new export has to keep the numbers.
- `cargo run --release -p tools --example flock -- sheet.png deer run` takes pictures of it beside a ewe, also for `graze`, `walk`, `trot`, `watch`, `hang`, `eaten` and `lie`.
