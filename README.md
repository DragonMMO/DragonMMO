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
| Walking, running, leaping, flying, diving, landing and swimming at any age | Health and growing up by eating |
| An 8 km map with one island: cliffs, forest, canyon, lake, rivers and a nest cave | Fish, and other dragons with a mind of their own |
| Flocks of sheep that graze, look up and run from dragons | Fighting and abilities other than breath |
| Hunger, hunting sheep, drinking fresh water and the Ember & Sky hotbar | Menus and guidance for new players |
| Sky, clouds, sea, day and night, three quality levels | A server, and playing together |
| Fire breath that flows around things and lights them. It burns grass and the leaves of trees | |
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

It is written in Rust with our own engine on top of wgpu. What the game is made of, with every number and what it means, is in `ontology/`: **[look around in it](https://hmatt1.github.io/DragonMMO/)**. A build checks it and makes code from it. More in [Architecture](docs/1-architecture.md).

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
| Abilities and combat | `crates/sim/src/breath.rs`, `crates/sim/src/burn.rs`, `crates/render/src/fire.rs`, only the breath and what it burns so far | Open |
| Animals and hunting | `art/sheep`, `crates/sim/src/systems`, `crates/sim/src/sheep.rs`, `crates/sim/src/hunt.rs`, `crates/flight/src/grasp.rs` | Flocks of sheep live on the island, and dragons hunt them |
| Rival dragons | none yet | Open |
| Online play | none yet | After the demo |

## Run it

You need Windows or Linux, a graphics card with a current Vulkan driver, [Git](https://git-scm.com) and [Rust](https://rustup.rs). On Windows, the Rust installer offers the Visual Studio C++ build tools if they are missing: say yes. On Linux, also install `pkg-config` and the ALSA development files (`libasound2-dev` on Debian and Ubuntu).

**1. Get the code**

```
git clone https://github.com/DragonMMO/DragonMMO.git
cd DragonMMO
```

**2. Get the assets.** The textures, models, island and sounds aren't in Git. They are in the release [Asset packs](https://github.com/DragonMMO/DragonMMO/releases/tag/assets). This downloads the ones that fit your version, about 780 MB, and puts them in place:

```
cargo run --release -p tools -- fetch
```

**3. Play**

```
cargo run --release
```

Click to start. The mouse says where to go, W A S D walk, and Space leaps into the air. There W flies where you look, S brakes, A and D go to the sides, Space rises, and Ctrl goes down and lands. Without a key the dragon stays in place, and Shift makes it faster. Near a flock of sheep a small symbol shows above it, and turns into the E key when you look at one that is close enough. Hold E to open the claws, and fly low over a sheep to grab it. Keep holding to eat it, or let go after the catch to carry it: then E eats it, Q drops it, and fire (the left mouse button) toasts it. **F1 shows every key**, and Esc frees the mouse.

**Ember & Sky.** Above the hotbar, orange shows shared fire charge and green shows stamina. When fire runs out, its picture dims until you can breathe fire again. The dials show food on the left and water on the right. Eat sheep to fill the first. Swim in a lake or river without breathing fire to fill the second. Press Esc and point at a symbol to see its name. The free camera (F) hides the hotbar.

The first build takes a few minutes. Its output goes to `target` and grows to several gigabytes. Set `CARGO_TARGET_DIR` to have it somewhere else, and keep it out of synced folders such as OneDrive. After each `git pull`, do step 2 again: it gets only what has changed.

To download the assets by hand, save the newest packs `textures`, `models`, `island` and `sounds` from the release into one folder. Leave them packed, and run `cargo run --release -p tools -- fetch from <folder>`. [Large assets](CONTRIBUTING.md#large-assets) says more.

## Docs

| Page | What is in it |
|---|---|
| [Status](STATUS.md) | The tracker: needs, milestones and known gaps |
| [Contributing](CONTRIBUTING.md) | Setting up, picking work, tools and checks |
| [How to change this game](AGENTS.md) | The ontology, its commands, and where each kind of change goes |
| [Code map](CODEMAP.md) | Every system, state, definition and file. Generated |
| [Rules](docs/RULES.md) | What must stay true, and what holds it. Generated |
| [Architecture](docs/1-architecture.md) | The two halves, the crates and the rules |
| [Modules](docs/6-modules.md) | Who can work on what at the same time |
| [Decisions](docs/7-decisions.md) | What is settled, assumed and open |
| [Style](docs/8-style.md) | How things look, move and sound, and how to make assets |
| [Demo](docs/4-demo.md) | What the first demo should be, and the milestones |
| [Flight and biology](docs/2-flight-and-biology.md) | The science, the cheats and the numbers |
| [Rendering](docs/3-rendering.md) | Hardware targets, frame budget and what wgpu allows |
| [Sound](docs/5-sound.md) | Recordings, mix and listening tests |
| [Dragon model](art/dragon/README.md) | Files, growth and how to rebuild it |
| [Sheep model](art/sheep/README.md) | Files, poses and how to rebuild it |
| [Credits](CREDITS.md) | Where every asset comes from, and libraries |

## Licence

[MIT](LICENSE), for code, art and sound.
