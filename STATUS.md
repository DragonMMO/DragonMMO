# Status

*Updated on 31 December 2026*

**You can be a dragon and fly around a whole island, but there is little to do there yet.** Movement, landscape, sound, trout, flocks of sheep, herds of deer and hunting them are built. Fighting is a [first try](docs/9-combat.md) with bites, dodges, claws that hold on, and fire. Growing is not built, and most of its design is open.

**Pull requests are welcome.** [Contributing](CONTRIBUTING.md) says how to begin. The [licence](LICENSE) is MIT, and [Credits](CREDITS.md) lists what has its own.

## Needed now

The most urgent is on top. *Free* means that nobody has taken it yet.

| # | Need | Done when | Who can do it | State |
|---|---|---|---|---|
| 2 | **A download for testers** who don't have Rust | Anyone can download a current build for Windows and start it with a double-click. The [licences of the libraries](CREDITS.md#libraries) are in it | Anyone who can build it | Started: the speed test folder of need 4 has a playable build in it. It can go into a release on GitHub |
| 3 | **Test flights** by people who didn't build it, also from the beach to the summit as an adult | We know if they want to keep flying, and what annoys them | Anyone who plays | After 2 |
| 4 | **Speed on a midrange PC** (RTX 4060 class) | `tools speed` ran there, and the numbers are in [Rendering](docs/3-rendering.md#measurements) | Anyone with such a PC | Free. A test folder for Windows is ready, ask the project owner for it |
| 5 | **Split the simulation**, so that each gameplay feature has its own files | [Split 1](docs/6-modules.md#where-we-still-collide) is in, and all tests pass | Rust | Free |
| 6 | **Split the renderer**, so that each effect has its own file | [Split 2](docs/6-modules.md#where-we-still-collide) is in, and pictures and times are the same | Rust and graphics | Free |
| 7 | **The generator of trees and small plants** | It is in `crates/tools`, so that anyone can change a tree and make it again | Project owner | Free |
| 8 | **Decide what thirst should do and how growing works.** [Eating](docs/2-flight-and-biology.md#hunger) and [drinking](docs/2-flight-and-biology.md#water) work | The answer is in [Decisions](docs/7-decisions.md) | Game design | Free |
| 10 | **A build folder that works on every PC** without a setting, and **automatic checks** of each pull request | `cargo run --release` works right after cloning and `tools fetch`, and GitHub runs the three checks of [Contributing](CONTRIBUTING.md#make-a-change) | Rust | Free |

## Next

| Need | Waits for |
|---|---|
| **128 dragons on a midrange card.** An RTX 5090 [holds 60 frames per second](docs/3-rendering.md#a-crowd-of-128) with them. Run the crowd test on a card like the RTX 4060 | |
| Choose between key poses and trained reflexes, and take the other one out | 3 |
| Build growth and the other needs | 5 and 8 |
| Catching trout. They [live in the lake and the river](docs/6-modules.md#running-today), but a dragon can't grab or eat one yet | 5 |
| Play the [first fights](docs/9-combat.md), and decide what is missing: claws, tail, what losing costs | 5, but only for the building |
| **A second island with a desert.** The land and its trees [stream already](docs/3-rendering.md#a-world-larger-than-the-memory). Next, kinds of ground, air and the generator of the land become data for each island | |
| Menus and guidance, and [split 3](docs/6-modules.md#where-we-still-collide) before them | 8 |

## Milestones

What each one means is in [Demo](docs/4-demo.md#build-order).

| # | Milestone | State | Still missing |
|---|---|---|---|
| 0 | Skeleton | **Done** | |
| 1 | Flight toy | **Built, not proven** | People who didn't build it want to keep flying (need 3) |
| 2 | Island | **Built, not proven** | The way from the beach to the summit is fun as an adult. It takes about two minutes (need 3) |
| 3 | Beauty | **Built, not measured** | 60 fps on a midrange PC (need 4) |
| 4 | Life | **Begun** | Growth, other needs, abilities, catching fish, rival, nest. Saves, all ages, flocks of sheep, herds of deer, trout, hunger and hunting exist |
| 5 | Polish | **Not begun** | Menus, guidance, sound for new things. Movement and the island already have sound |

## Known gaps

Small things that are known and may be a good start:

- Burning grass and trees have no sound yet, and burnt land never grows back. The light of fire casts no shadows.
- Fireballs borrow the sounds of the breath, of landings and of hits, only deeper. They need their own. Opponents don't throw any yet.
- A dragon that catches fire borrows the sound of an ignition and its own call, only higher. It needs a cry of its own, and the hiss of a jet that lands.
- Catching prey has no sound of its own yet. Drinking borrows the quiet sounds of paddling.
- The game starts with an adult on the plateau, not with a hatchling in the nest.
- Swimming still uses the first way to move, with muscles. Walking and flying have moved on to key poses.
- The hotbar shows fire charge, stamina, food and water. Menus and gamepad support are still missing.
- Dragons look different only by chance, in 193 traits. Genes and young that inherit them are not built, and nobody can choose a look yet. On steep ground, long tails and draped wings may still touch it.
- Every snapshot holds the [looks](docs/10-looks.md) of all dragons, though they hardly ever change. Online that is too much.
- The skin of a wing gets grainy where the sun only just grazes it.
- In a test of 672 dives all over the island, 5 hit something.
- The flight table of the trained reflexes was scaled to the current size and not measured again.

## Keeping this page true

- **You take something:** put your name in its state.
- **You finish something:** take it off the list, update the milestone and the date, and move up what waited for it. Do this in the same pull request.
- **You find a new need:** add it under *Next*. *Needed now* stays at ten or fewer.

Each need can become an issue on GitHub, and this page links to it.
