# Modules

The goal is that many people work at the same time and rarely touch the same file. A module is an area that one person or a small group can look after. It owns its folders, talks to the rest through a **contract**, and can be tested on its own.

The crates already keep most areas apart. Inside some of them, single files still collect everybody's changes. Both are written down here: [what exists](#running-today), [what is missing](#not-started), and [what we want to split](#where-we-still-collide).

## Running today

| Module | Owns | Contract with the rest | Test it alone |
|---|---|---|---|
| **Flight and movement** | `crates/flight`, `crates/trainer`, `dragon/poses`, `dragon/flight` and `dragon/crashing`, `flight.mind` | Gets a wish (`Steer`) and its surroundings (`Around`), gives a `Pose` and what it hit (`Touch`) | `cargo test --release -p flight`, `tools film` |
| **Dragon model and rig** | `art/dragon`, `crates/rig`, `dragon.skin` | The [skeleton](#contracts). Turns a `Pose` into bones | `cargo test --release -p rig`, `tools film` |
| **Looks of dragons** | `crates/looks`, `appearance.rs` in `crates/sim/src`, `looks.py` and `coat.py` in `art/dragon/build`, `coat.wgsl` in `crates/render/src/shaders`, `dragon/looks`, `dragon/traits`, `dragon/styles` | A `Look` in each dragon of a snapshot is a list of numbers. `Dress` is what the rig and the renderer get of it. [Looks](11-looks.md) says how to add to it | `cargo test --release -p looks`, `cargo test --release -p sim --test looks`, `tools looks`, `tools film` with `look=5` |
| **Creatures** | `art/<name>`, `assets/creatures`, `animal.rs` in `crates/protocol/src`, `herd.rs` and `pasture.rs` in `crates/sim/src`, `hoofed.rs` and `creatures.rs` in `crates/rig/src`, `creatures.rs` in `crates/render/src`, `creature.rs` and `herds.rs` in `crates/tools/src`, the systems `think`, `walk`, `fall`, `roast` and `restock`, `creatures`, `regions` | [Creatures](12-creatures.md) says how to add one. They see dragons in the simulation, and each snapshot has a list of `Animal`, with the number of its creature and its form | `cargo test --release -p sim --test herd --test regions`, `cargo test --release -p rig hoofed`, `cargo run --release -p tools -- herds`, `cargo run --release -p tools --example herd` for pictures |
| **Fish** | `fish.rs` in `crates/protocol/src`, `crates/sim/src`, `crates/rig/src` and `crates/tools/src`, the system `swim`, and the rest like other creatures | Sees dragons and the fresh water of the island in the simulation, and gives a list of `Fish` in each snapshot. Where one breaks the surface, the client makes rings and a small sound | `cargo test --release -p sim --test fish`, `cargo test --release -p rig fish`, `cargo run --release -p tools --example fish` for pictures |
| **Fights** | `strike.rs`, `dodge.rs`, `rake.rs`, `grapple.rs` and `hurl.rs` in `crates/flight/src`, `combat.rs`, `grapple.rs`, `fireball.rs`, `oil.rs` and `minds.rs` in `crates/sim/src`, `combat.rs` and `fireball.rs` in `crates/protocol/src`, `abilities.rs`, `throw.rs`, `duel.rs`, `health.rs` and `arrow.rs` in `crates/client/src`, the systems `decide`, `aim`, `meet`, `clinch`, `wrestle`, `hurl` and `scorch`, `dragon/combat`, `dragon/minds` | Gets the wish to bite, swipe, snap or throw a ball of fire, takes health from whom jaws, claws and fire hit, and puts a `Fight` into each dragon of a snapshot. A hit never moves a body, only claws that hold on do. A mind only sends what a player could send | `cargo test --release -p sim --test duel --test grapple --test dodge --test fireball`, `tools duels` |
| **Hunting and hunger** | `hunt.rs` and `needs.rs` in `crates/sim/src`, `grasp.rs` in `crates/flight/src`, `limp.rs` in `crates/rig/src`, `hints.rs` and `marks.rs` in `crates/client/src`, the systems `live`, `choose`, `grab` and `digest`, `dragon/hunt`, `dragon/needs` | Commands `Hunt` and `Drop`. `fed` of each dragon and `Loose` of each animal in the snapshot | `cargo test --release -p sim --test hunt`, `cargo test --release -p flight --test grasp`, `tools film` with `claws`, `snatch`, `meal`, `chew`, `throat`, `toss` or `strike` |
| **Thirst and drinking** | `drink.rs` in `crates/sim/src` and in `crates/flight/src`, `fresh.rs` in `crates/world/src`, `rings.rs` in `crates/render/src`, `pools.rs` in `crates/client/src`, the systems `live` and `seek`, `dragon/needs`, `dragon/drinking` | Command `Hunt`, one key for both. `pool`, `drinks` and `water` of each dragon in the snapshot, `gulps` in its pose | `cargo test --release -p sim --test drink`, `cargo test --release -p flight --test drink`, `tools film` with `drink`, `dip`, `gulps`, `rings`, `swallow` or `sips` |
| **Island and world data** | `crates/world`, `crates/tools/src/island`, `assets/island` | `Island` answers: height, floor, water, ground, named places. It [loads tiles by need](1-architecture.md#world-data), so nobody goes through all of them | `cargo test --release -p world`, `tools island` |
| **Plants, rocks and ground** | `rocks`, `flowers`, `twigs`, `textures` and `portraits` in `crates/tools/src`, `assets/models`, `assets/textures`, `scenery` | File formats in `world`, and the numbers in `scenery` | `tools models`, `tools shots` |
| **Rendering** | `crates/render` with its shaders | Gets a `Scene` once and a `Frame` for each picture. Knows nothing of the simulation | `cargo test --release -p render`, `tools shots`, `speed`, `pops` |
| **Sound** | `crates/client/src/sound`, `assets/sounds`, `client/sound` | Listens to snapshots and the camera. Never changes the game | `cargo test --release -p client sound::` |
| **Simulation, messages and saves** | `crates/sim`, `crates/protocol`, `crates/deeds`, `crates/core`, `world` | Commands in, snapshots out | `cargo test --release -p sim -p protocol` |
| **Controls, camera and UI** | the rest of `crates/client`, `client/keys`, `client/camera`, `client/words` | Sends commands, shows snapshots | `cargo test --release -p client`, play it |
| **Ontology and its build** | `ontology`, `crates/defs`, and every file that says it is generated | [What the build promises](RULES.md#the-ontology). Each module owns its own data in it | `uv run dragon-ontology check` and `uv run pytest` in `ontology` |
| **Measuring and tools** | `film`, `shots`, `speed`, `pops` in `crates/tools/src` | Uses all crates, and no crate uses it | Run them |
| **Start and download** | `crates/packs`, `boot.rs` in `crates/client/src`, `download`, `.github` | Fills the folder `assets` before the game reads it | `cargo test --release -p packs`, `download/make.sh` |

`tools film` is short for `cargo run --release -p tools -- film`. Names without an ending, such as `dragon/needs`, are files in `ontology/schema`, `ontology/shapes` and `ontology/data`. `flight.mind` is in `assets/data`.

## Not started

These need design as much as code. The homes are proposals.

| Module | Proposed home | Needs from others | Open |
|---|---|---|---|
| **Growth and other needs** | [needs.rs](../crates/sim/src/needs.rs) and `dragon/needs` track hunger and hydration | Effort and mass from flight, water from the island | Which other needs, how fast one grows |
| **Abilities and combat** | Systems of their own and `dragon/abilities`. The first one is [breath.rs](../crates/sim/src/breath.rs) with `dragon/fire` | Poses, sounds, effects | Which abilities there are besides bite, claws, dodge, fire breath and fireball. [Fights](9-combat.md) says what works already |
| **Effects on dragons** | `sim/src/effects.rs`, the systems `endure` and `react`, and a file for each family in `ontology/data/effects`. [It works already](15-effects.md) | Whatever gives one, such as fire, food and creatures | [Which ones come next](15-effects.md#what-the-form-can-say), and effects for animals |
| **Burning land** | `burn.rs` in [sim](../crates/sim/src/burn.rs) and [render](../crates/render/src/burn.rs), and [burns.rs](../crates/world/src/burns.rs) in `world`. It works already | `Snapshot.lit` says what caught fire | Whether and when burnt land grows back, sounds of burning |
| **Catching fish** | `hunt.rs` in `sim` | A way to grab something under water | How one catches a trout, and how much it fills |
| **Animals with other bodies**, such as birds | Files of their own in `protocol`, `sim` and `rig`, as fish have them. [Creatures](12-creatures.md) says what is data already, and those with hooves need no code | A model in `art/` and a region to live in | Which ones come next |
| **Rival dragons** | [minds.rs](../crates/sim/src/minds.rs) has opponents for a duel | Only a mind that sends commands, as a player does | What they want when nobody calls them, when they attack |
| **Nest, death and return** | `sim/src/nest.rs` | Saves, the nest cave | What dying costs |
| **HUD, menus and guidance** | `client/src/hotbar.rs`, `hints.rs`, `marks.rs`, `arrow.rs` and `health.rs` | `render/src/text.rs` draws pictures, symbols and text | Menus and guidance. [Style](8-style.md#ui) says how it looks |
| **Particles and effects** | `render/src/effects.rs`. Fire is in [jets.rs](../crates/render/src/jets.rs), its smoke in [fumes.rs](../crates/render/src/fumes.rs), dragons that burn in [blaze.rs](../crates/render/src/blaze.rs), what it burns in [burn.rs](../crates/render/src/burn.rs), what flies up in a collision or in the wind of a dodge in [dust.rs](../crates/render/src/dust.rs), and threads of mist behind wings in [trails.rs](../crates/render/src/trails.rs) | Events in snapshots | Steam, dust of landings and ordinary wingbeats, blood or none |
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
| **Traits** | `TraitName` in [looks.ttl](../ontology/schema/dragon/looks.ttl). New ones go to its end | Looks, saves, and later genes |
| **Saves** | [save.rs](../crates/sim/src/save.rs) | Old saves and new code. The build asks for a higher `saveVersion` when what a save holds has changed |
| **Deeds** | [deeds](../crates/deeds/src/lib.rs) is their form, [deeds.jsonld](../ontology/data/deeds.jsonld) says which ones there are, and [deeds.rs](../crates/sim/src/deeds.rs) finds them | Dragons and whatever wants to know what they just did: meals, and later quests, abilities and growth. It tells and never asks. Each tick has its own list, which is complete after the system `tell` |
| **State and systems** | [state.ttl](../ontology/schema/state.ttl) and [systems.jsonld](../ontology/data/systems.jsonld) | All features of the simulation. Says who may read and change what, and in which order |

## Where we still collide

Proposed splits, the most useful first. Each one is a task of its own, should change nothing that a player notices, and is best done before several people build on that file. [Status](../STATUS.md#needed-now) says which ones are up now.

| # | Today | Who gets stuck | Split |
|---|---|---|---|
| 1 | *Done.* Each system of the simulation has a file of its own, and what a save holds is generated. `protocol` has files for animals, fish and fights, and one for everything else | Everyone who adds gameplay | Messages by feature, see [below](#the-shape-of-a-gameplay-feature) |
| 2 | `render/src/frame.rs` has 1,800 lines: every pipeline, every target and the order of all passes | Everyone who adds an effect | One file for each group of passes, such as sky, clouds, water, grass, shadows and glow. `frame.rs` keeps only the order |
| 3 | `client/src/main.rs` mixes the window and the text on screen. *Done:* keys are a table of actions, in the ontology | UI and controls | `ui` and `app` |
| 4 | Sound is inside the client, and tied to its `Game` in one function | Sound and client | A crate `sound` that gets snapshots, island and camera |
| 5 | The client, the tools and the tests each load the island, the reflexes and the rig in their own way. *Done:* numbers have one loader, `Definitions::read` | Whoever adds an asset | One loader that all of them use |
| 6 | The dragon's body is constants in `anatomy.rs` | Whoever adds a species | Decide first how much of a [species](7-decisions.md#open) is data |

## The shape of a gameplay feature

One feature is a few entries in the ontology, a file for each of its systems, and a part of the messages. For hunger:

```
ontology/schema/dragon/needs.ttl       what its numbers mean          ontology/schema/state.ttl    its components
ontology/shapes/dragon/needs.ttl       what they may be               ontology/data/systems.jsonld its systems: order, reads, changes
ontology/data/dragon/needs.jsonld      its numbers

crates/sim/src/systems/live.rs         one file for each system
crates/sim/src/systems/digest.rs
crates/sim/src/needs.rs                maths that they share, and tests
crates/protocol/src/lib.rs             what clients may ask for and get to see
```

The build makes the components, what a save holds and the order of a tick from that. Systems don't call each other. They read each other's components, or a list that is made anew in each tick, such as `Deeds`.

## Files that can't be merged

Git can't join two versions of a binary file. For these, one person works at a time, and says so in an issue first.

| File | What to do |
|---|---|
| `assets/packs.ron` | It names one version of each [pack of large assets](../CONTRIBUTING.md#large-assets). If two people change the same pack, the second one fetches the pack of the first, makes the change again and runs `tools pack` |
| `assets/island/tiles` | Never edit or merge by hand. Merge the code in `crates/tools/src/island` and run `tools island` again |
| `art/dragon/Dragon.blend` and `.glb` | Comes from `art/dragon/build`. Merge the scripts and rebuild. Compare the skeleton with the old one |
| `assets/data/flight.mind`, `crates/trainer/progress.bin` | Whoever changes the body, the muscles or the air trains again, see [Contributing](../CONTRIBUTING.md#training-the-reflexes) |
| `assets/textures/trees` | Pictures of far trees. Run `tools portraits` after a change to a tree |
| `ontology/data/scenery.jsonld` | It is text, but tiles name objects by their `tileNumber`. Give new ones the next free number |
| What the build of the ontology generates | Merge what is in `ontology`, take either side of the rest, and run `uv run dragon-ontology build` |
