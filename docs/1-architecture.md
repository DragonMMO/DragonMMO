# Architecture

## The one big idea

The game is two halves that only talk through messages, even in singleplayer.

```
        client                                   simulation
 input, camera, UI,      -- commands -->     movement, time, saves
 bones, sound,                               later: biology, AI, combat
 rendering               <-- snapshots --    (runs with no window or GPU)
```

- **Commands** say what the player wants: "fly there, climb, with all my strength, catch that sheep, or drink". Later also "bite".
- **Snapshots** say what is true: the hour, and for each dragon its place, pose, mass, strength and how full it is. Later also health.

In the demo both halves run in one program and messages pass through memory. Going online later means putting a network in between. That is a lot of work, but it isn't a rewrite.

## From a key to a picture

1. The client turns mouse and keys into a wish (`Steer`) and sends it as a command.
2. 60 times a second, the simulation follows the commands, moves every dragon, sheep, deer and trout and publishes a snapshot.
3. For each picture, the client blends the last two snapshots. `rig` turns poses into bones, the camera follows, and sound listens.
4. `render` gets a `Frame` with camera, hour, weather, dragons, sheep, deer, trout and text, and draws it.

## Crates

| Crate | Job | May depend on |
|---|---|---|
| `core` | Units, math types, ids, clock. Named `dragon_core` in code, because Rust has its own `core` | nothing of ours |
| `flight` | The dragon as a body: joints, muscles, air on the wings, legs, reflexes, key poses. No engine code | `core` |
| `rig` | Turns the pose of that body into the bones of the model, moves the legs, neck and ears of the sheep and deer, and lets trout swim | `core`, `flight`, `looks`, `protocol`, `world` |
| `looks` | The [traits](10-looks.md) in which dragons differ, and the shapes and colours that follow from them | `core`, `world` |
| `protocol` | Command and snapshot types | `core`, `flight`, `looks` |
| `world` | Terrain tiles, weather, content file formats | `core` |
| `sim` | The simulation: entities, time, saves. Biology, AI and combat belong here too | `core`, `flight`, `looks`, `protocol`, `world` |
| `render` | Everything that touches wgpu | `core`, `looks`, `world` |
| `client` | The game program: window, input, camera, UI, audio | all of the above |
| `tools` | Asset cooking, terrain generation, benchmarks, films of moving dragons | all of the above |
| `trainer` | Teaches the reflexes to fly. Runs before the game, never in it | `core`, `flight` |

`sim` never depends on `render` or `client`. wgpu types never leave `render`.

[Modules](6-modules.md) goes on from here: who owns what, the contracts between areas, and the files we want to split so that more people can work at once.

## Rules

1. **The client never changes the world.** It sends commands and draws snapshots.
2. **The simulation runs without a window.** Every gameplay test runs headless.
3. **There is no "the player" in the simulation.** There are dragons, and some are controlled by a player. Two dragons controlled by two players work today and have to keep working.
4. **Fixed 60 Hz simulation.** Rendering runs at any rate and blends between the last two snapshots.
5. **All simulation state can be saved and loaded.** Saves have a version number.
6. **Numbers live in data files.** Weather, poses, hunger, sheep and the sound mix are text files that reload while the game runs. Abilities should be too.
7. **Real units everywhere.** Metres, kilograms, seconds, watts. Y is up.
8. **One feature, one place.** A new feature gets files of its own instead of growing a shared one. [The shape we aim for](6-modules.md#the-shape-of-a-gameplay-feature) is still a proposal.

To keep rules 1 and 3 honest, F4 in the game converts every message to bytes and back, and pressing it again adds 0.1 s of delay each way.

## Positions

The simulation stores positions as 64-bit floats. The renderer subtracts the camera position and works in 32-bit floats. This costs almost nothing now, and it avoids jitter if worlds get much larger.

## World data

The world has room for 32 km, with the first island in its middle. Only land that exists costs anything. Everything else is open sea.

Land is cut into tiles. Those of scale 0 are 256 m wide with a height every metre, and four coarser scales show the same land from farther away. `assets/island/tiles/list` names all of them.

- **Tiles load when somebody needs them**, and go after 30 s in which nobody did. See `tiles.rs` in `world`.
- **Whoever needs a tile that isn't there waits for it.** So the simulation gives the same result on every disk. It asks for the land around each dragon 2 s ahead, so it hardly ever waits.
- **The renderer never waits**, except after a jump. It shows coarser land until the fine one is there.
- **A tree or rock has a number** made of its tile and its place there. New land doesn't change the numbers of the old.

A tile holds a height map, ground materials, water and placed objects. The nest cave, cliffs and boulders are meshes placed on top of the height map. A second layer of the tile says how far cliffs and boulders stand above the ground, so dragons walk on the rock that they see. `Island::height` includes it, and `Island::bare_height` leaves it out.

The island comes from code in `crates/tools/src/island`: a drawn outline and ridges, then rivers and rain that wear the land down, then rock towers, cliffs in front of everything steep, and trees where they like to grow. The same code always makes the same island.

## Build or borrow

| Part | Choice | Why |
|---|---|---|
| Renderer, flight, biology, terrain, tools | Ours | This is what makes the game different |
| Graphics API | wgpu 31 | Current release. See [Rendering](3-rendering.md) for its limits |
| Entities | `bevy_ecs` on its own, without the Bevy engine | Has scheduling and change tracking, which networking will need. Used in `sim` only |
| The body of a dragon | Ours, in `flight` | A jointed body with stiff muscles and air on every joint needs its own solver, and it has to run thousands of times faster than the game for training |
| Collision between bodies | Rapier, 64-bit version, if we need it | Not added yet: a dragon meets the ground, the cave, the crags and the trunks of trees by itself |
| Window and input | `winit`, plus a gamepad library | Standard |
| Audio | Our stereo mixer, CPAL for the device, Claxon for FLAC and `rtrb` for the queue | The client can play [the same mix](5-sound.md) through a sound card or into a file during a test |
| Networking | Nothing yet. QUIC through `quinn` is the first candidate | Decided after the demo |

wgpu ships breaking releases every three to five months. We upgrade between milestones, never during one.

## Online later

**Kept ready now:** the command and snapshot split, a headless simulation, stable entity ids, a fixed tick, saveable state, and support for more than one player.

**Not being built for the demo:** a server program, movement prediction, bandwidth limits, accounts, databases, anti-cheat, chat.

## Testing

- `flight` runs whole dragons of several sizes: glide and climb, walking, take-off, landing, dives and how they end, and standing on a slope. `trainer exam` prints the numbers.
- `sim` runs headless: two players at once, saves, the nest cave, the first flight of a hatchling, landings all over the island, dives at the sea and all over the island, and that no wind carries a dragon. Starving and growing up follow with the gameplay.
- A recorded list of commands replayed on the same build must give the same result.
- `render` has a fixed fly-through that records GPU time for each pass: `tools speed`.
- The example `crowd` in `client` measures a full server: 128 dragons that all breathe fire into a forest. [Rendering](3-rendering.md#a-crowd-of-128) has the numbers.
- `client` checks the recordings, plays a flight through the sound mixer and visits the island by ear. These tests run without a sound card.

## Practical note

Keep the repository, or at least Cargo's `target` folder, outside any cloud-synced folder such as OneDrive. Build output is many gigabytes of constantly changing files, and syncing it slows builds and can lock files. `.cargo/config.toml` names that folder for one particular PC, and the variable `CARGO_TARGET_DIR` takes its place on yours.
