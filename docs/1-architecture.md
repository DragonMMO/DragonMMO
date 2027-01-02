# Architecture

## The one big idea

The game is two halves that only talk through messages, even in singleplayer.

```
        client                                   simulation
 input, camera, UI,      -- commands -->     movement, time, saves
 bones, sound,                               biology, AI, combat
 rendering               <-- snapshots --    (runs with no window or GPU)
```

- **Commands** say what the player wants: "fly there, climb, with all my strength, catch that sheep, drink, bite, or dodge to the left".
- **Snapshots** say what is true: the hour, and for each dragon its place, pose, mass, strength, health and how full it is.

In the demo both halves run in one program and messages pass through memory. Going online later means putting a network in between. That is a lot of work, but it isn't a rewrite.

## Server and client

There is no server program yet. When these pages say *server*, they mean the simulation, `crates/sim`: a server would run that, and nothing of the client.

| | Server | Client |
|---|---|---|
| Code | `sim` | `client`, `render`, `rig` |
| Both have | `protocol`, `flight`, `world`, `defs`, `core` | the same |
| Does | Every system: flight, bites, health, fire, hunting, drinking, opponents, animals, fish, time | Keys, camera, hotbar, hints, sound, dust, pictures |
| Knows | All state, and what a save holds | The last two snapshots, and what it makes of them |

Which side each system, each piece of state, each definition and each file belongs to is in the [code map](../CODEMAP.md#where-it-runs) and on the [site](site/index.html#sides). The build finds it out from the code. It also refuses a client that asks the simulation anything outside of `game.rs`, where the connection to a server would go.

Before there can be a server, this has to change:

- **Orders for testing**, such as another weight, hour or place, work for anyone who sends them. A server has to refuse them from players.
- **The roar of a player is only a sound in their own client**, so nobody else would hear it. Those of opponents are in the snapshots already.
- **Saving and loading** happens in the client, in `game.rs`.
- **Drops of fire**: the client works them out from snapshots with `Jets`, which is in `sim`. That part has to move into a crate that both have.

## From a key to a picture

1. The client turns mouse and keys into a wish (`Steer`) and sends it as a command.
2. 60 times a second, the simulation follows the commands, moves every dragon, animal and fish and publishes a snapshot.
3. For each picture, the client blends the last two snapshots. `rig` turns poses into bones, the camera follows, and sound listens.
4. `render` gets a `Frame` with camera, hour, weather, dragons, animals and fish by their creature, and text, and draws it. Models of creatures load when one is near.

## Crates

| Crate | Job | May depend on |
|---|---|---|
| `core` | Units, math types, ids, clock. Named `dragon_core` in code, because Rust has its own `core` | nothing of ours |
| `defs` | The types of all definitions, generated from the [ontology](#the-ontology), and the reader of their numbers | nothing of ours |
| `flight` | The dragon as a body: joints, muscles, air on the wings, legs, reflexes, key poses. No engine code | `core`, `defs` |
| `rig` | Turns the pose of that body into the bones of the model, moves the legs, neck and ears of animals with hooves, and lets fish swim | `core`, `defs`, `flight`, `looks`, `protocol`, `world` |
| `looks` | The [traits](11-looks.md) in which dragons differ, and the shapes and colours that follow from them | `core`, `defs`, `world` |
| `protocol` | Command and snapshot types | `core`, `defs`, `flight`, `looks`, `world` |
| `world` | Terrain tiles, weather, content file formats | `core`, `defs` |
| `packs` | Makes the packs of large assets, and gets them when the game starts | `world` |
| `sim` | The simulation: entities, time, saves. Biology, AI and combat belong here too | `core`, `defs`, `flight`, `looks`, `protocol`, `world` |
| `render` | Everything that touches wgpu | `core`, `defs`, `looks`, `world` |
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
6. **Numbers live in the [ontology](#the-ontology).** Weather, poses, hunger, sheep, keys and the sound mix are there, and reload while the game runs. Abilities should be too.
7. **Real units everywhere.** Metres, kilograms, seconds, watts. Y is up.
8. **One feature, one place.** A new feature gets files of its own instead of growing a shared one, in [this shape](6-modules.md#the-shape-of-a-gameplay-feature).

To keep rules 1 and 3 honest, F4 in the game converts every message to bytes and back, and pressing it again adds 0.1 s of delay each way.

These and all others are in [Rules](RULES.md), with the check, test or shape that holds each of them.

## The ontology

What the game is made of is written down once, in `ontology/`, in formats that machines can check. [Why an ontology](10-why-an-ontology.md) says what that is good for, and when not to use it.

```
 schema/*.ttl    OWL      what there can be: definitions, state, entities, units, and what each field means
 shapes/*.ttl    SHACL    what is allowed: least, most, and rules between numbers
 data/*.jsonld   JSON-LD  what there is: every number, every key, every creature, and every system
 rules.ttl                what must stay true, and what holds it
        |
        v
 dragon-ontology build    checks everything, and writes nothing if something is wrong
        |
        +--> assets/data/game.ron, client.ron    the numbers
        +--> crates/defs, components.rs, ...     types, state, the order of the systems, what each may touch
        +--> CODEMAP.md, docs/RULES.md, docs/site    what people read
```

- **Definitions are fixed**, and components hold only what changes. An entity is an id with components.
- **Each system says what it reads and changes.** A test asks the compiled system what it can reach and compares. So the [site](site/index.html#systems) can show who changed something before a system sees it.
- **The game doesn't know any of this.** At run time there are only plain Rust types and two text files, and it refuses those if somebody changed them by hand.

[AGENTS.md](../AGENTS.md) says where each kind of change goes.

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
- A recorded list of commands replayed on the same build must give the same result. `dragon-ontology replay` plays 135 scenarios with an older version and with this one, and compares every tick.
- The example `balance` in `sim` plays the game with simple computer players and compares what it measures with targets from the ontology.
- The tests in `ontology/tests` break the ontology in every way that a check knows, and expect a clear message.
- `render` has a fixed fly-through that records GPU time for each pass: `tools speed`.
- The example `crowd` in `client` measures a full server: 128 dragons that all breathe fire into a forest. [Rendering](3-rendering.md#a-crowd-of-128) has the numbers.
- `client` checks the recordings, plays a flight through the sound mixer and visits the island by ear. These tests run without a sound card.

## Practical note

Keep the repository, or at least Cargo's `target` folder, outside any cloud-synced folder such as OneDrive. Build output is many gigabytes of constantly changing files, and syncing it slows builds and can lock files. [Set up](../CONTRIBUTING.md#set-up) says how to move it.
