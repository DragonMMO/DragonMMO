# DragonMMO

*A community project. The name is a working title.*

![A hatchling and an adult dragon](art/dragon/renders/dragon_family.png)

The first goal is a **small singleplayer demo on one island**, built so that it can become an online world later.
**Join our Discord: https://discord.gg/9RkuZuSSH**

## Status

**You can be a dragon and fly around a whole island, but there is nothing to do there yet.**

What we need most right now:

1. **Contributor structure & organization** IN PROGRESS, if you have ideas on how to improve the contribution format and organization please post on Discord!
2. **Gameplay Ideas** Please post on discord, or adjust documentation for plans and submit that as a PR!
3. **Modules built out** the gameplay is still extremely early, see below for modules to be built out and improved. 
4. **A midrange PC** to measure performance

**The project is extremely early, so now is the time for initiative! If you have a good idea, submit it!**
It is intended to keep the architecture as modularized as possible to keep merging from multiple contributors clean and organized. 

**[The tracker](STATUS.md)** says who can do each of these, what is free to take, what comes next, and how far each milestone is.

| Works | Doesn't exist yet |
|---|---|
| Walking, running, leaping, flying, diving, landing, crashing and swimming at any age | Growing up by eating |
| An 8 km map with one island: cliffs, forest, canyon, lake, rivers and a nest cave | Other animals, and rival dragons that live on the island |
| Flocks of sheep and small herds of deer that graze, look up and run from dragons. Every world has them in other places. Trout in the lake and the river that rise, jump and dart away | The tail, lasting wounds and what losing a fight costs |
| A first try at fighting: call an opponent, bite, swipe, dodge, grab it and wrestle, rake its back, burn, bleed, and charge fireballs that burst | |
| Hunger, hunting sheep and deer, drinking fresh water and the Ember & Sky hotbar | Menus and guidance for new players |
| Sky, clouds, sea, day and night, three quality levels | A server, and playing together |
| Fire breath that bends with the head, lights what is around it and leaves black smoke. It burns grass and the leaves of trees | |
| Sound for movement, voice and places | |
| Save and load, and a simulation that takes several players | |

## How it fits together

The game is two halves that only talk through messages, even in singleplayer. That is what makes online play possible later, and what lets people work on both sides at once.

```
   assets/  island, models, textures, sounds, numbers   <-- made by --  tools, trainer, art/, ontology/
      |
      v
   client                                      sim
   window, input, camera,   -- commands -->    the truth: dragons, time, saves
   text on screen, sound    <-- snapshots --   (no window, no graphics card)
      |                                          |
      +-- rig      pose to bones                 +-- flight   how a dragon moves
      +-- render   everything on the GPU         +-- world    the land and its data
```

It is written in Rust with our own engine on top of wgpu. What the game is made of, with every number and what it means, is in `ontology/`: **[look around in it](docs/site/index.html)**. A build checks it and makes code from it. More in [Architecture](docs/1-architecture.md).

## Modules

Each area can be worked on without waiting for the others. [Modules](docs/6-modules.md) says what each one owns, how it talks to the rest, how to test it alone, and where we still get in each other's way.

| Area | Where | State |
|---|---|---|
| Flight and movement | `crates/flight`, `crates/trainer` | Playable |
| Dragon model and rig | `art/dragon`, `crates/rig` | Playable |
| Island and world data | `crates/world`, `crates/tools/src/island` | Playable |
| Plants, rocks and ground | `assets/models`, `assets/textures`, `crates/tools` | Playable |
| Rendering | `crates/render` | Playable |
| Sound | `crates/client/src/sound`, `assets/sounds` | Playable |
| Simulation, messages and saves | `crates/sim`, `crates/protocol` | Base is there |
| Ontology and its build | `ontology`, `crates/defs` | Works |
| Controls, camera and UI | `crates/client` | Controls, hotbar and world markers work |
| Needs and growth | `crates/sim/src/systems/live.rs` and `digest.rs` | Food and water work, growth is open |
| Abilities and combat | `crates/sim/src/combat.rs`, `crates/sim/src/breath.rs`, `crates/sim/src/burn.rs`, `crates/sim/src/fireball.rs`, the systems `aim`, `meet`, `scorch`, `clinch`, `wrestle` and `hurl`, `crates/render/src/jets.rs`. [How fights work](docs/9-combat.md) | A first try, open |
| Effects on dragons | `ontology/data/effects`, `crates/sim/src/effects.rs`, the systems `endure` and `react`. [How effects work](docs/15-effects.md) | Works, with burning, bleeding and two meals |
| Animals and hunting | `ontology/data/creatures`, `ontology/data/regions.jsonld`, `art/<name>`, `crates/sim/src/systems`, `crates/sim/src/herd.rs`, `crates/sim/src/fish.rs`, `crates/sim/src/hunt.rs`, `crates/flight/src/grasp.rs` | Sheep and deer live on the island, and dragons hunt them. Trout live in fresh water, and nobody can catch them yet. The [bestiary](docs/site/bestiary.html) shows all |
| Rival dragons | `crates/sim/src/minds.rs` and the system `decide`, opponents for a duel | A first try, open |
| Online play | none yet | After the demo |

## Play it

**A download for Windows comes soon.** Until then, [build it yourself](#build-it-yourself).

Click to start. The mouse says where to go, W A S D walk, and Space leaps into the air. There W flies where you look, S brakes until it stays in place, A and D turn and fly to the sides, Space rises, and Ctrl goes down and lands. Without a key the dragon glides on, or stays in place once you have braked, and Shift makes it faster. Near a flock of sheep or a herd of deer a small symbol shows above it, and turns into the E key when you look at one that is close enough. Hold E to open the claws, and fly low over a sheep or a deer to grab it. Keep holding to eat it, or let go after the catch to carry it: then hold E to eat it or tap E to drop it, and fire (the right mouse button) toasts it. Hold 1 to charge a fireball, and let go to throw it. A ring shows where it will burst, and dots show its way there. If your target moves, bring the ring to the small circle ahead of it, and let go when it is amber. A longer charge makes a larger one. O calls an opponent. Left-click to bite, press 2 to swipe with your claws, or press Q while holding A or D to roll sideways out of its way. Space, Ctrl and S dodge up, down and back. Hold E close to it to grab it, in the air or on the ground. From behind that costs stamina, but it can't bite back, and 2 rakes its back with both paws and kicks you off. Do that before your stamina runs out. An arrow says where it is, Left Alt looks at it, and L sends it away. **F1 shows every key**, and Esc frees the mouse.

**Ember & Sky.** Each of the eight slots has a key that stays the same: both mouse buttons, Q, R and 1 to 4. Two slots are still empty. Above the hotbar, orange shows shared fire charge and green shows stamina. When fire runs out, its picture dims until you can breathe fire again. The dials show food on the left and water on the right. Eat sheep or deer to fill the first. A deer fills more. Hold E at a lake or river, or while you swim in one, to drink and fill the second. Press Esc and point at a symbol to see its name. The free camera (P) hides the hotbar.

## Build it yourself

You need Windows or Linux, a graphics card with a current Vulkan driver, [Git](https://git-scm.com) and [Rust](https://rustup.rs). On Windows, the Rust installer offers the Visual Studio C++ build tools if they are missing: say yes. On Linux, also install `pkg-config` and the ALSA development files (`libasound2-dev` on Debian and Ubuntu).

```
git clone https://github.com/DragonMMO/DragonMMO.git
cd DragonMMO
cargo run --release
```

The first build takes a few minutes. Then the game gets the [large assets](CONTRIBUTING.md#large-assets), which aren't in Git, about 880 MB. After each `git pull`, the same command gets what has changed.

The build output goes to `target` and grows to several gigabytes. If the project is in a synced folder such as OneDrive, [put it somewhere else](CONTRIBUTING.md#set-up).

To download the assets by hand, save the newest packs `textures`, `models`, `island`, `sounds` and all that begin with `creature-` from the release into one folder. Leave them packed, and run `cargo run --release -p tools -- fetch from <folder>`. [Large assets](CONTRIBUTING.md#large-assets) says more.

## Docs

| Page | What is in it |
|---|---|
| [Status](STATUS.md) | The tracker: needs, milestones and known gaps |
| [Contributing](CONTRIBUTING.md) | Setting up, picking work, tools and checks |
| [How to change this game](AGENTS.md) | The ontology, its commands, and where each kind of change goes |
| [Code map](CODEMAP.md) | Every system, state, definition and file. Generated |
| [Rules](docs/RULES.md) | What must stay true, and what holds it. Generated |
| [Architecture](docs/1-architecture.md) | The two halves, the crates and the rules |
| [Why an ontology](docs/10-why-an-ontology.md) | What it is good for, what it costs, and when not to use it |
| [Modules](docs/6-modules.md) | Who can work on what at the same time |
| [Decisions](docs/7-decisions.md) | What is settled, assumed and open |
| [Style](docs/8-style.md) | How things look, move and sound, and how to make assets |
| [Demo](docs/4-demo.md) | What the first demo should be, and the milestones |
| [Flight and biology](docs/2-flight-and-biology.md) | The science, the cheats and the numbers |
| [Looks](docs/11-looks.md) | Why every dragon looks different, and how to add to it |
| [Creatures](docs/12-creatures.md) | How to add an animal, with one data file and one model, and say where it lives |
| [Abilities](docs/13-abilities.md) | A plan for creatures that do special things, put together from pieces |
| [Effects](docs/15-effects.md) | How everything works that is on a dragon for a while, such as fire, wounds and a good meal. [The list](docs/site/effects.html) of them |
| [Rendering](docs/3-rendering.md) | Hardware targets, frame budget and what wgpu allows |
| [Sound](docs/5-sound.md) | Recordings, mix and listening tests |
| [Dragon model](art/dragon/README.md) | Files, growth and how to rebuild it |
| [Sheep model](art/sheep/README.md) | Files, poses and how to rebuild it |
| [Deer model](art/deer/README.md) | Files, where it comes from and what the game does with it |
| [Trout model](art/trout/README.md) | Files, where it comes from and how it moves |
| [Credits](CREDITS.md) | Where every asset comes from, and libraries |

## Licence

[MIT](LICENSE), for code, art and sound.
