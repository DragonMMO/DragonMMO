# Modules

The goal is that many people work at the same time and rarely touch the same file. A module is an area that one person or a small group can look after. It owns its folders, talks to the rest through a **contract**, and can be tested on its own.

The crates already keep most areas apart. Inside some of them, single files still collect everybody's changes. Both are written down here: [what exists](#running-today), [what is missing](#not-started), and [what we want to split](#where-we-still-collide).

## Running today

| Module | Owns | Contract with the rest | Test it alone |
|---|---|---|---|
| **Flight and movement** | `crates/flight`, `crates/trainer`, `poses.ron`, `flight.mind` | Gets a wish (`Steer`) and its surroundings (`Around`), gives a `Pose` and what it hit (`Touch`) | `cargo test --release -p flight`, `tools film` |
| **Dragon model and rig** | `art/dragon`, `crates/rig`, `dragon.skin` | The [skeleton](#contracts). Turns a `Pose` into bones | `cargo test --release -p rig`, `tools film` |
| **Looks of dragons** | `crates/looks`, `looks.ron`, `looks.py` and `coat.py` in `art/dragon/build`, `coat.wgsl` in `crates/render/src/shaders` | A `Look` in each dragon of a snapshot is a list of numbers. `Dress` is what the rig and the renderer get of it. [Looks](10-looks.md) says how to add to it | `cargo test --release -p looks`, `tools looks`, `tools film` with `look=5` |
| **Sheep and deer** | `art/sheep`, `art/deer`, `sheep.rs` in `crates/protocol/src`, `crates/sim/src` and `crates/rig/src`, `deer.rs` in `crates/tools/src`, `sheep.ron`, `sheep.skin`, `deer.skin` | Sees dragons in the simulation, and gives a list of `Sheep` in each snapshot. A deer is one of the kinds in it, with its own model and size | `cargo test --release -p sim --test sheep`, `cargo test --release -p rig sheep` |
| **Trout** | `art/trout`, `trout.rs` in `crates/protocol/src`, `crates/sim/src`, `crates/rig/src` and `crates/tools/src`, `trout.ron`, `trout.skin` | Sees dragons and the fresh water of the island in the simulation, and gives a list of `Trout` in each snapshot. Where one breaks the surface, the client makes rings and a small sound | `cargo test --release -p sim --test trout`, `cargo test --release -p rig trout`, `cargo run --release -p tools --example trout` for pictures |
| **Fights** | `strike.rs`, `grapple.rs` and `hurl.rs` in `crates/flight/src`, `combat.rs`, `grapple.rs`, `fireball.rs`, `oil.rs` and `minds.rs` in `crates/sim/src`, `combat.rs` and `fireball.rs` in `crates/protocol/src`, `abilities.rs`, `throw.rs`, `duel.rs`, `health.rs` and `arrow.rs` in `crates/client/src`, `combat.ron`, `minds.ron` | Gets the wish to bite, snap or throw a ball of fire, takes health from whom jaws and fire hit, and puts a `Fight` into each dragon of a snapshot. A hit never moves a body, only claws that hold on do. A mind only sends what a player could send | `cargo test --release -p sim --test duel --test grapple --test dodge --test fireball`, `tools duels` |
| **Hunting and hunger** | `hunt.rs` and `needs.rs` in `crates/sim/src`, `grasp.rs` in `crates/flight/src`, `limp.rs` in `crates/rig/src`, `hints.rs` and `marks.rs` in `crates/client/src`, `hunt.ron`, `needs.ron` | Commands `Hunt` and `Drop`. `fed` of each dragon and `Loose` of each sheep in the snapshot | `cargo test --release -p sim --test hunt`, `cargo test --release -p flight --test grasp`, `tools film` with `claws`, `snatch`, `meal`, `chew`, `throat`, `toss` or `strike` |
| **Thirst and drinking** | `drink.rs` in `crates/sim/src` and in `crates/flight/src`, `fresh.rs` in `crates/world/src`, `rings.rs` in `crates/render/src`, `pools.rs` in `crates/client/src`, `needs.ron` | Command `Hunt`, one key for both. `pool`, `drinks` and `water` of each dragon in the snapshot, `gulps` in its pose | `cargo test --release -p sim --test drink`, `cargo test --release -p flight --test drink`, `tools film` with `drink`, `dip`, `gulps`, `rings`, `swallow` or `sips` |
| **Island and world data** | `crates/world`, `crates/tools/src/island`, `assets/island` | `Island` answers: height, floor, water, ground, named places. It [loads tiles by need](1-architecture.md#world-data), so nobody goes through all of them | `cargo test --release -p world`, `tools island` |
| **Plants, rocks and ground** | `rocks`, `flowers`, `twigs`, `textures` and `portraits` in `crates/tools/src`, `assets/models`, `assets/textures`, `nature.ron` | File formats in `world`, and the order of the list in `nature.ron` | `tools models`, `tools shots` |
| **Rendering** | `crates/render` with its shaders | Gets a `Scene` once and a `Frame` for each picture. Knows nothing of the simulation | `cargo test --release -p render`, `tools shots`, `speed`, `pops` |
| **Sound** | `crates/client/src/sound`, `assets/sounds`, `audio.ron` | Listens to snapshots and the camera. Never changes the game | `cargo test --release -p client sound::` |
| **Simulation, messages and saves** | `crates/sim`, `crates/protocol`, `crates/core`, `dragon.ron` | Commands in, snapshots out | `cargo test --release -p sim -p protocol` |
| **Controls, camera and UI** | the rest of `crates/client` | Sends commands, shows snapshots | `cargo test --release -p client`, play it |
| **Measuring and tools** | `film`, `shots`, `speed`, `pops`, `packs` in `crates/tools/src` | Uses all crates, and no crate uses it | Run them |

`tools film` is short for `cargo run --release -p tools -- film`. The `.ron` files and `flight.mind` are in `assets/data`.

## Not started

These need design as much as code. The homes are proposals.

| Module | Proposed home | Needs from others | Open |
|---|---|---|---|
| **Growth and other needs** | [needs.rs](../crates/sim/src/needs.rs) and `needs.ron` track hunger and hydration | Effort and mass from flight, water from the island | Which other needs, how fast one grows |
| **Abilities and combat** | `sim/src/abilities.rs`, `abilities.ron`. The first one is [breath.rs](../crates/sim/src/breath.rs) with `breath.ron` | Poses for swipes, sounds, effects | Which abilities there are besides bite, dodge, fire breath and fireball. [Fights](9-combat.md) says what works already |
| **Burning land** | `burn.rs` in [sim](../crates/sim/src/burn.rs) and [render](../crates/render/src/burn.rs), and [burns.rs](../crates/world/src/burns.rs) in `world`. It works already | `Snapshot.lit` says what caught fire | Whether and when burnt land grows back, sounds of burning |
| **Catching fish, and other animals** | `hunt.rs` in `sim` for the catch. One that lives like a sheep becomes another `Kind` of them, as the deer did. Any other gets files of its own in `protocol`, `sim` and `rig`, like the trout. Each needs a model in `art/` | A way to grab something under water, a model and a rig, places to live | How one catches a trout, how much it fills, which species come next |
| **Rival dragons** | [minds.rs](../crates/sim/src/minds.rs) has opponents for a duel | Only a mind that sends commands, as a player does | What they want when nobody calls them, when they attack |
| **Nest, death and return** | `sim/src/nest.rs` | Saves, the nest cave | What dying costs |
| **HUD, menus and guidance** | `client/src/hotbar.rs`, `hints.rs`, `marks.rs`, `arrow.rs` and `health.rs` | `render/src/text.rs` draws pictures, symbols and text | Menus and guidance. [Style](8-style.md#ui) says how it looks |
| **Particles and effects** | `render/src/effects.rs`. Fire is in [jets.rs](../crates/render/src/jets.rs), its smoke in [fumes.rs](../crates/render/src/fumes.rs), dragons that burn in [blaze.rs](../crates/render/src/blaze.rs), what it burns in [burn.rs](../crates/render/src/burn.rs), and what flies up in a collision in [dust.rs](../crates/render/src/dust.rs) | Events in snapshots | Steam, dust of landings and wingbeats, blood or none |
| **Online play** | a new crate `server` | Everything above keeps to the message rule | After the demo |

## Contracts

A contract is what lets two modules change without asking each other. Change one in a small pull request of its own, before the work that needs it, and tell the modules on both sides.

| Contract | Where | Between |
|---|---|---|
| **Commands and snapshots** | [protocol](../crates/protocol/src/lib.rs) | Simulation and client. Must survive as bytes: F4 in the game tests that |
| **Surroundings** | `Around` in [dragon.rs](../crates/flight/src/dragon.rs) | Flight and world. `sim` answers with the island in [place.rs](../crates/sim/src/place.rs) |
| **Wish and pose** | `Steer` in [pilot.rs](../crates/flight/src/pilot.rs), [pose.rs](../crates/flight/src/pose.rs) | Whoever steers, flight, rig and sound |
| **Skeleton** | Names and rest pose of the 120 bones in `Dragon.glb`, and the joints in [anatomy.rs](../crates/flight/src/anatomy.rs) | Art, rig and flight. The rig finds bones by name, so a renamed bone stops the game |
| **Picture** | `Scene`, `Frame` and `Camera` in [frame.rs](../crates/render/src/frame.rs) | Client, tools and renderer |
| **Island** | [island.rs](../crates/world/src/island.rs), [tile.rs](../crates/world/src/tile.rs) | Whoever makes the land, and all who stand on it |
| **Asset files** | [model.rs](../crates/world/src/model.rs), [skin.rs](../crates/world/src/skin.rs), [texture.rs](../crates/world/src/texture.rs) | Tools that write, renderer that reads |
| **Traits** | The list in [looks](../crates/looks/src/lib.rs). New ones go to its end | Looks, saves, and later genes |
| **Saves** | [save.rs](../crates/sim/src/save.rs) | Old saves and new code. Raise `VERSION` with every change |

## Where we still collide

Proposed splits, the most useful first. Each one is a task of its own, should change nothing that a player notices, and is best done before several people build on that file. [Status](../STATUS.md#needed-now) says which ones are up now.

| # | Today | Who gets stuck | Split |
|---|---|---|---|
| 1 | All of the simulation is in `sim/src/lib.rs`: commands, systems and snapshot. A new feature also edits `save.rs` and `protocol` | Everyone who adds gameplay | One file for each feature, see [below](#the-shape-of-a-gameplay-feature) |
| 2 | `render/src/frame.rs` has 1,800 lines: every pipeline, every target and the order of all passes | Everyone who adds an effect | One file for each group of passes, such as sky, clouds, water, grass, shadows and glow. `frame.rs` keeps only the order |
| 3 | `client/src/main.rs` mixes the window, all keys and the text on screen | UI and controls | `input`, `ui` and `app`, with keys as a table of actions |
| 4 | Sound is inside the client, and tied to its `Game` in one function | Sound and client | A crate `sound` that gets snapshots, island and camera |
| 5 | The client, the tools and the tests each load the island, the reflexes and the rig in their own way | Whoever adds a data file | One loader that all of them use |
| 6 | The dragon's body is constants in `anatomy.rs`, and the dragons of the lookout are in `rig` | Whoever adds a species | Decide first how much of a [species](7-decisions.md#open) is data |

## The shape of a gameplay feature

*Proposed. The code doesn't work this way yet; split 1 creates it.*

One feature is one file in `sim`, one data file, and one part of the messages:

```
crates/sim/src/needs.rs        its components, its systems, what it saves, its tests
crates/protocol/src/needs.rs   what clients may ask for and get to see
assets/data/needs.ron          its numbers, read again with F5
```

`sim/src/lib.rs` then only lists the features and their order in a tick. Features don't call each other. They read each other's components or leave events, so that taking one out of the list still leaves a game that runs.

## Files that can't be merged

Git can't join two versions of a binary file. For these, one person works at a time, and says so in an issue first.

| File | What to do |
|---|---|
| `assets/packs.ron` | It names one version of each [pack of large assets](../CONTRIBUTING.md#large-assets). If two people change the same pack, the second one fetches the pack of the first, makes the change again and runs `tools pack` |
| `assets/island/tiles` | Never edit or merge by hand. Merge the code in `crates/tools/src/island` and run `tools island` again |
| `art/dragon/Dragon.blend` and `.glb` | Comes from `art/dragon/build`. Merge the scripts and rebuild. Compare the skeleton with the old one |
| `assets/data/flight.mind`, `crates/trainer/progress.bin` | Whoever changes the body, the muscles or the air trains again, see [Contributing](../CONTRIBUTING.md#training-the-reflexes) |
| `assets/textures/trees` | Pictures of far trees. Run `tools portraits` after a change to a tree |
| `assets/data/nature.ron` | It is text, but tiles name objects by their place in the list. Add new ones at the end |
