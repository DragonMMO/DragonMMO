# Status

*Updated on 2 January 2027*

**You can be a dragon and fly around a whole island, but there is little to do there yet.** Movement, landscape, sound, trout, flocks of sheep, herds of deer and hunting them are built. More animals need [one data file and one model](docs/12-creatures.md) each. Fighting is a [first try](docs/9-combat.md) with bites, claws that swipe and hold on, dodges, and fire. Growing is not built, and most of its design is open.

**Pull requests are welcome.** [Contributing](CONTRIBUTING.md) says how to begin. The [licence](LICENSE) is MIT, and [Credits](CREDITS.md) lists what has its own.

## Needed now

The most urgent is on top. *Free* means that nobody has taken it yet.

| # | Need | Done when | Who can do it | State |
|---|---|---|---|---|
| 2 | **A download for testers** who don't have Rust | Anyone can download a current build for Windows and start it with a double-click. The [licences of the libraries](CREDITS.md#libraries) are in it | Anyone who can build it | [Built](CONTRIBUTING.md#the-download-for-players). Missing: the first release, and the link to it in the README |
| 3 | **Test flights** by people who didn't build it, also from the beach to the summit as an adult | We know if they want to keep flying, and what annoys them | Anyone who plays | After 2 |
| 4 | **Speed on a midrange PC** (RTX 4060 class) | `tools speed` ran there, and the numbers are in [Rendering](docs/3-rendering.md#measurements) | Anyone with such a PC | Free. A test folder for Windows is ready, ask the project owner for it |
| 6 | **Split the renderer**, so that each effect has its own file | [Split 2](docs/6-modules.md#where-we-still-collide) is in, and pictures and times are the same | Rust and graphics | Free |
| 7 | **The generator of trees and small plants** | It is in `crates/tools`, so that anyone can change a tree and make it again | Project owner | Free |
| 8 | **Decide what thirst should do and how growing works.** [Eating](docs/2-flight-and-biology.md#hunger) and [drinking](docs/2-flight-and-biology.md#water) work | The answer is in [Decisions](docs/7-decisions.md) | Game design | Free |

## Next

| Need | Waits for |
|---|---|
| **128 dragons on a midrange card.** An RTX 5090 [holds 60 frames per second](docs/3-rendering.md#a-crowd-of-128) with them, also when all of them fight in fire. Seven such games at once on that card each hold it too, also on High, so a card like the RTX 4060 should. It then draws only 0.36 to 0.54 of the pixels along each side while everything burns. Run `cargo run --release -p client --example crowd -- 128 high together=1` on one, with and without `brawl`, and on an older processor | |
| Choose between key poses and trained reflexes, and take the other one out | 3 |
| Build growth and the other needs | 8 |
| Creatures that do special things to a dragon. [Abilities](docs/13-abilities.md) is a plan for that, and [effects](docs/15-effects.md) already say what happens to the dragon | Its questions |
| Play with the first [effects](docs/15-effects.md#what-there-is-today), and decide if wounds and meals feel right | |
| Catching trout. They [live in the lake and the river](docs/6-modules.md#running-today), but a dragon can't grab or eat one yet | |
| Play the [first fights](docs/9-combat.md), and decide what is missing: the tail, lasting wounds, what losing costs | |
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
| 4 | Life | **Begun** | Growth, other needs, abilities, catching fish, rival, nest. Saves, all ages, sheep, deer, trout, hunger and hunting exist |
| 5 | Polish | **Not begun** | Menus, guidance, sound for new things. Movement and the island already have sound |

## Known gaps

Small things that are known and may be a good start:

- Burning grass and trees have no sound yet, and burnt land never grows back. The light of fire only casts shadows of what is in the picture.
- A wound that bleeds only shows as a symbol on the screen. There is no blood on the skin, and no sound.
- Fireballs borrow the sounds of the breath, of landings and of hits, only deeper. They need their own. Opponents don't throw any yet.
- A dragon that catches fire borrows the sound of an ignition and its own call, only higher. It needs a cry of its own, and the hiss of a jet that lands.
- Catching prey has no sound of its own yet, and a bite in a fight borrows the sound of a collision. Drinking borrows the quiet sounds of paddling.
- The game starts with an adult on the plateau, not with a hatchling in the nest.
- Deer have no female and no young. The [bestiary](docs/site/bestiary.html) says what each animal lacks.
- Swimming still uses the first way to move, with muscles. Walking and flying have moved on to key poses.
- The hotbar shows fire charge, stamina, food and water. Menus and gamepad support are still missing.
- Dragons look different only by chance, in 193 traits. Genes and young that inherit them are not built, and nobody can choose a look yet. On steep ground, long tails and draped wings may still touch it.
- Every snapshot holds the [looks](docs/11-looks.md) of all dragons, though they hardly ever change. Online that is too much.
- Fights between two hatchlings take 21 s in the middle of 128 tries, and between juveniles 24 s. The target says 25 or more. The balance runs only try 16, which happen to be longer.
- In a test of 672 dives all over the island, 5 hit something.
- The flight table of the trained reflexes was scaled to the current size and not measured again.

## Keeping this page true

- **You take something:** put your name in its state.
- **You finish something:** take it off the list, update the milestone and the date, and move up what waited for it. Do this in the same pull request.
- **You find a new need:** add it under *Next*. *Needed now* stays at ten or fewer.

Each need can become an issue on GitHub, and this page links to it.
