# Trout

A copperfin trout, 0.5 m long in the model and 0.26 to 0.6 m in the game. It has one material, 16 bones, at most 4 bones per vertex, and three levels: 2,880, 719 and 179 triangles.

`cargo run --release -p tools -- creature trout` turns it into the files that the game loads. On the way there it

- makes it 0.5 m long, with the origin in the middle of its body,
- smooths the normals. In these files every triangle is flat, and one would see each of them in the light. The edges of fins stay sharp,
- gives the four paired fins a back side, because they are single sheets,
- takes the three pictures out of the full model. They are the same in all three.

Swimming is code, in [the rig](../../crates/rig/src/fish.rs), and the same for all fish. The files hold no animations. How fish live is in [the simulation](../../crates/sim/src/fish.rs). Which numbers a trout has is in [trout.jsonld](../../ontology/data/creatures/trout.jsonld), and where its shoals live in [regions.jsonld](../../ontology/data/regions.jsonld).

Only this text and `model.json` are in Git. `cargo run --release -p tools -- fetch trout` gets the files. [Large assets](../../CONTRIBUTING.md#large-assets) says how to publish new ones.

| File | Use |
| --- | --- |
| `copperfin_trout_lod0.glb`, `_lod1.glb`, `_lod2.glb` | The three levels, each with its pictures: `BaseColor`, `Normal` (green up) and roughness in green |
| `copperfin_trout_source.blend` | All three with their skeleton, for Blender 4.3 or newer |

## Where it comes from

A contributor made it for this project with AI tools: ChatGPT made the concept picture, Meshy (with a paid plan) the mesh and a first skeleton of 29 bones, and ChatGPT helped to make both lighter. By their own account they used no assets of others.

- **Our other models come from scripts** that Opus 5.6 writes, see [Style](../../docs/8-style.md#models). This one doesn't, so nobody can make it again from this folder. Changes go into the `.blend` file.
- **Before it is published**, the contributor has to confirm that they have the rights to give it away under the [MIT licence](../../LICENSE). Their notes leave that open.

## Notes

- The nose points along +Z and up is +Y in the `.glb` files. The left fins end in `_L`.
- There are no bones for the mouth and the gills, so neither can open.
- The bones have to keep their names, because the rig looks for them.
